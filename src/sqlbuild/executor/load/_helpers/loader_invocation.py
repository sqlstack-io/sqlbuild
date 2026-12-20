"""Loader context construction and loader return-value interpretation."""

from __future__ import annotations

import logging
import time
from collections.abc import Callable, Mapping
from typing import Any

from sqlbuild._native import (
    DiscoveredLoaderFunction,
    HardCodedRelationOwnerKind,
    SourceEntry,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.load._helpers.execution import (
    is_untargeted_self_managed_intermediate,
    row_write_entry,
)
from sqlbuild.executor.load._helpers.relation_refs import (
    build_loader_relation_refs,
    build_source_relation_refs,
)
from sqlbuild.executor.load.models import (
    LoaderDestination,
    LoaderRefBindings,
    LoaderResult,
    LoaderRunState,
    LoaderSkipResult,
    LoadExecutionResult,
    LoadRuntimeParams,
)
from sqlbuild.executor.node_results.models import NodeResultEnvelope
from sqlbuild.executor.python_nodes.classes.runtime_relation_guard import RuntimeRelationGuard
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.provider.main.runtime import _empty_provider_container
from sqlbuild.python_nodes.models import SqlResourceRef
from sqlbuild.python_nodes.types import SqlResourceRefKind
from sqlbuild.runtime.contracts.types import ExecutionResourceKind


def build_loader_run_state(
    *,
    source_entry: SourceEntry,
    loader_function: DiscoveredLoaderFunction,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    connection: Any,
    destination: LoaderDestination,
    runtime: LoadRuntimeParams,
    statement_recorder: StatementRecorder,
    ref_bindings: LoaderRefBindings,
    on_progress: Callable[[str], None] | None,
) -> LoaderRunState:
    """SQLBuild's side of one loader function's run, which its `LoaderContext` wraps."""

    destination_relation: str = destination.relation
    destination_name: str = destination.name
    return LoaderRunState(
        adapter=adapter,
        connection_config=connection_config,
        connection=connection,
        destination=destination_relation,
        destination_database=source_entry.database,
        destination_schema=source_entry.schema,
        destination_name=destination_name,
        run_id=runtime.run_id,
        runtime_dir=runtime.runtime_dir,
        target=runtime.target,
        target_config=runtime.target_config,
        vars=runtime.vars,
        is_reload=runtime.is_reload,
        use_color=runtime.use_color,
        logger=logging.getLogger(f"sqlbuild.loader.{loader_function.name}"),
        statement_recorder=statement_recorder,
        loader_refs=build_loader_relation_refs(
            adapter=adapter,
            connection=connection,
            entries=ref_bindings.loader_ref_entries or {},
            statement_recorder=statement_recorder,
        ),
        source_refs=build_source_relation_refs(
            adapter=adapter,
            connection=connection,
            entries=ref_bindings.source_ref_entries or {},
            statement_recorder=statement_recorder,
        ),
        providers=(
            runtime.providers if runtime.providers is not None else _empty_provider_container()
        ),
        result_store=runtime.result_store,
        on_progress=on_progress,
        relation_guard=ref_bindings.relation_guard,
    )


def build_loader_relation_guard(
    *,
    source_entry: SourceEntry,
    loader_function: DiscoveredLoaderFunction,
    adapter: BaseAdapter,
    runtime: LoadRuntimeParams,
    loader_ref_entries: Mapping[Callable[..., object], SourceEntry] | None,
    warnings: list[str],
) -> RuntimeRelationGuard | None:
    """Return the hard-coded relation guard for one loader run, or None when enforcement is off."""

    if runtime.project_relations is None:
        return None
    return RuntimeRelationGuard(
        owner_label=f"loader '{loader_function.name}'",
        owner_kind=HardCodedRelationOwnerKind.LOADER,
        project_relations=runtime.project_relations,
        dialect=adapter.sql_analysis_dialect(),
        default_database=adapter.default_database(),
        default_schema=adapter.default_schema(),
        warnings=warnings,
        own_refs=frozenset(
            {SqlResourceRef(kind=SqlResourceRefKind.SOURCE, name=source_entry.name)}
        ),
        upstream_loader_by_source={
            entry.name: getattr(function, "__name__", entry.name)
            for function, entry in (loader_ref_entries or {}).items()
        },
    )


def interpret_loader_return(
    *,
    raw_rows: object,
    source_entry: SourceEntry,
    loader_function: DiscoveredLoaderFunction,
    destination_relation: str,
    resource_kind: ExecutionResourceKind,
    statement_recorder: StatementRecorder,
    start: float,
) -> LoadExecutionResult | None:
    """Map non-row loader return values to results; None means rows follow."""

    if isinstance(raw_rows, LoaderSkipResult):
        return LoadExecutionResult(
            source_name=source_entry.name,
            loader_name=loader_function.name,
            status=ExecutionStatus.SKIPPED,
            target=destination_relation,
            resource_kind=resource_kind,
            staging_relation=None,
            rows_affected=0,
            duration_ms=int((time.monotonic() - start) * 1000),
            lifecycle_events=statement_recorder.snapshot(),
            skip_mode=raw_rows.mode,
            skip_reason=raw_rows.reason,
        )
    if isinstance(raw_rows, LoaderResult):
        if source_entry.write_strategy is not None:
            raise ExecutorInputError(
                f"Managed source '{source_entry.name}' loader '{loader_function.name}' "
                "returned ctx.result(...); managed loaders must return dict rows "
                "or ctx.skip(...)"
            )
        return LoadExecutionResult(
            source_name=source_entry.name,
            loader_name=loader_function.name,
            status=ExecutionStatus.SUCCESS,
            target=destination_relation,
            resource_kind=resource_kind,
            staging_relation=None,
            rows_affected=None,
            duration_ms=int((time.monotonic() - start) * 1000),
            lifecycle_events=statement_recorder.snapshot(),
            result_payload=raw_rows.payload,
            result_metadata=raw_rows.metadata,
            result_materialized=raw_rows.materialized,
        )
    if isinstance(raw_rows, NodeResultEnvelope):
        raise ExecutorInputError(
            f"Loader '{loader_function.name}' returned a node result envelope; "
            "use ctx.result(...) to return this loader's own result"
        )
    if raw_rows is None:
        if is_untargeted_self_managed_intermediate(
            source_entry=source_entry,
            loader_function=loader_function,
        ):
            raise ExecutorInputError(
                f"Loader '{loader_function.name}' returned no rows and has no destination declared"
            )
        if source_entry.write_strategy is not None:
            raise ExecutorInputError(
                f"Source '{source_entry.name}' defines write_strategy but loader "
                f"'{loader_function.name}' returned no rows"
            )
        return LoadExecutionResult(
            source_name=source_entry.name,
            loader_name=loader_function.name,
            status=ExecutionStatus.SUCCESS,
            target=destination_relation,
            resource_kind=resource_kind,
            staging_relation=None,
            rows_affected=None,
            duration_ms=int((time.monotonic() - start) * 1000),
            lifecycle_events=statement_recorder.snapshot(),
        )
    if row_write_entry(source_entry).write_strategy is None:
        raise ExecutorInputError(
            f"Source '{source_entry.name}' loader '{loader_function.name}' returned rows "
            "but source has no write_strategy"
        )
    return None
