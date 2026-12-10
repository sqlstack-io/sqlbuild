"""Source loader execution."""

from __future__ import annotations

import asyncio
import time
from collections.abc import Callable, Mapping
from dataclasses import replace
from typing import Any

from sqlbuild._native import CostContext, DiscoveredLoaderFunction, SourceEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.relations.main.resolve_qualified_name_parts import (
    resolve_qualified_name_parts,
)
from sqlbuild.executor.load._helpers.cursor_window import self_managed_cursor_read
from sqlbuild.executor.load._helpers.execution import load_resource_kind
from sqlbuild.executor.load._helpers.loader_invocation import (
    build_loader_relation_guard,
    build_loader_run_state,
    interpret_loader_return,
)
from sqlbuild.executor.load.classes.loader_context import LoaderContext
from sqlbuild.executor.load.constants import LOADER_READ_PHASE, LOADER_WRITE_PHASE
from sqlbuild.executor.load.main._run_on_engine import run_on_engine
from sqlbuild.executor.load.models import (
    LoaderDestination,
    LoaderRefBindings,
    LoaderRunState,
    LoadExecutionResult,
    LoadRuntimeParams,
)
from sqlbuild.executor.load_sessions.main._load_connection import load_connection
from sqlbuild.executor.load_sessions.main._privilege_failure import privilege_failure
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.main._node_error_code import node_error_code
from sqlbuild.provider.main.runtime import invoke_with_providers
from sqlbuild.runtime.contracts.types import ExecutionResourceKind
from sqlbuild.runtime.observability.classes.operation_lifecycle import OperationLifecycle


def execute_source_load(
    *,
    source_entry: SourceEntry,
    loader_function: DiscoveredLoaderFunction,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    connection: Any,
    runtime: LoadRuntimeParams,
    statement_recorder: StatementRecorder,
    loader_ref_entries: Mapping[Callable[..., object], SourceEntry] | None = None,
    source_ref_entries: Mapping[str, SourceEntry] | None = None,
    on_progress: Callable[[str], None] | None = None,
) -> LoadExecutionResult:
    """Run one loader through its target's load connection; SQLLoad writes strategy rows."""

    warnings: list[str] = []
    result: LoadExecutionResult = _execute_source_load(
        source_entry=source_entry,
        loader_function=loader_function,
        adapter=adapter,
        connection_config=connection_config,
        connection=connection,
        runtime=runtime,
        statement_recorder=statement_recorder,
        ref_bindings=LoaderRefBindings(
            loader_ref_entries=loader_ref_entries,
            source_ref_entries=source_ref_entries,
            relation_guard=build_loader_relation_guard(
                source_entry=source_entry,
                loader_function=loader_function,
                adapter=adapter,
                runtime=runtime,
                loader_ref_entries=loader_ref_entries,
                warnings=warnings,
            ),
        ),
        on_progress=on_progress,
    )
    if not warnings:
        return result
    return replace(result, warning_messages=tuple(warnings))


def _execute_source_load(
    *,
    source_entry: SourceEntry,
    loader_function: DiscoveredLoaderFunction,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    connection: Any,
    runtime: LoadRuntimeParams,
    statement_recorder: StatementRecorder,
    ref_bindings: LoaderRefBindings,
    on_progress: Callable[[str], None] | None = None,
) -> LoadExecutionResult:
    destination_name: str = (
        source_entry.table if source_entry.table is not None else source_entry.name
    )
    destination_relation: str = resolve_qualified_name_parts(
        adapter=adapter,
        database=source_entry.database,
        schema=source_entry.schema,
        name=destination_name,
    )
    start: float = time.monotonic()
    resource_kind: ExecutionResourceKind = load_resource_kind(source_entry)
    phase: str = LOADER_WRITE_PHASE
    try:
        with load_connection(
            adapter=adapter,
            connection_config=connection_config,
            connection=connection,
            loader_connection_config=runtime.loader_connection_config,
        ) as (connection_config, connection):
            if not runtime.schema_prepared and not _loader_schema_exists(
                adapter=adapter, connection=connection, source_entry=source_entry, runtime=runtime
            ):
                adapter.ensure_schema(
                    connection=connection,
                    database=source_entry.database,
                    schema=source_entry.schema,
                    statement_recorder=statement_recorder,
                )
            phase = LOADER_READ_PHASE
            context: LoaderRunState = build_loader_run_state(
                source_entry=source_entry,
                loader_function=loader_function,
                adapter=adapter,
                connection_config=connection_config,
                connection=connection,
                destination=LoaderDestination(relation=destination_relation, name=destination_name),
                runtime=runtime,
                statement_recorder=statement_recorder,
                ref_bindings=ref_bindings,
                on_progress=on_progress,
            )
            if source_entry.write_strategy is not None:
                phase = LOADER_WRITE_PHASE
                return run_on_engine(
                    source_entry=source_entry,
                    loader_function=loader_function,
                    adapter=adapter,
                    connection_config=connection_config,
                    runtime=runtime,
                    sqlbuild=context,
                )
            cursor: dict[str, object] = self_managed_cursor_read(
                source_entry=source_entry,
                runtime=runtime,
                adapter=adapter,
                connection=connection,
                statement_recorder=statement_recorder,
            )
            with (
                CostContext.resource_scope(
                    resource_type="loader", resource_name=loader_function.name, phase="load"
                ),
                OperationLifecycle(operation_kind="loader", operation_name="managed_source_load"),
            ):
                returned: object = invoke_with_providers(
                    function=loader_function.function,
                    context=LoaderContext.from_read(
                        {
                            "table": loader_function.name,
                            "source": loader_function.name,
                            "cursor": cursor,
                            "is_reload": runtime.is_reload,
                        },
                        logger=context.logger,
                        sqlbuild=context,
                    ),
                    providers=runtime.providers,
                )
            early_result: LoadExecutionResult | None = interpret_loader_return(
                raw_rows=returned,
                source_entry=source_entry,
                loader_function=loader_function,
                destination_relation=destination_relation,
                resource_kind=resource_kind,
                statement_recorder=statement_recorder,
                start=start,
            )
            if early_result is not None:
                return early_result
            phase = LOADER_WRITE_PHASE
            return run_on_engine(
                source_entry=source_entry,
                loader_function=loader_function,
                adapter=adapter,
                connection_config=connection_config,
                runtime=runtime,
                sqlbuild=context,
                returned=returned,
            )
    except (Exception, asyncio.CancelledError) as error:
        reported: BaseException = (
            privilege_failure(
                error=error,
                connection_config=runtime.loader_connection_config or connection_config,
                table=destination_relation,
            )
            or error
        )
        return failed_result(
            LoadExecutionResult,
            reason=f"Loader {phase} failed",
            error=reported,
            code=node_error_code(error),
            phase=phase,
            source_name=source_entry.name,
            loader_name=loader_function.name,
            target=destination_relation,
            resource_kind=resource_kind,
            rows_affected=None,
            duration_ms=int((time.monotonic() - start) * 1000),
            lifecycle_events=statement_recorder.snapshot(),
        )


def _loader_schema_exists(
    *, adapter: BaseAdapter, connection: Any, source_entry: SourceEntry, runtime: LoadRuntimeParams
) -> bool:
    """Whether a `loader_connection` finds the schema; a role without CREATE can't re-create it."""

    return (
        runtime.loader_connection_config is not None
        and source_entry.schema is not None
        and adapter.schema_exists(
            connection=connection, database=source_entry.database, schema=source_entry.schema
        )
    )
