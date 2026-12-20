"""Build-scheduler adapter for load and sink nodes: one SQLLoad run each, or its skip."""

from __future__ import annotations

import time
from collections.abc import Callable, Mapping, Sequence
from dataclasses import replace
from itertools import chain
from typing import Any

from sqlbuild._native import (
    BuildVerdicts,
    CompiledObjectKey,
    CompiledResourceType,
    CostContext,
    LoadPlanEntry,
    PlanOutput,
    SinkPlanEntry,
    SourceEntry,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.compiler.python_nodes.types import SkipMode
from sqlbuild.executor.build.constants import BUILD_WORKER_FAILED_CODE
from sqlbuild.executor.build.models import BuildCallbacks, BuildIndexes, BuildRuntimeParams
from sqlbuild.executor.load.main._loader_bookkeeping import loader_bookkeeping
from sqlbuild.executor.load.main._skipped_result import skipped_load_result
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.load_privileges.main._refused_load import refused_load
from sqlbuild.executor.load_sessions.constants import SOURCE_LOADS
from sqlbuild.executor.load_sessions.main._load_config import load_config
from sqlbuild.executor.loads.main._load_sessions import load_sessions
from sqlbuild.executor.loads.main._persist_load_result import persist_load_result
from sqlbuild.executor.loads.main._run_load import run_load
from sqlbuild.executor.loads.main._run_sink import run_sink
from sqlbuild.executor.loads.main._sink_destination_sessions import sink_destination_sessions
from sqlbuild.executor.loads.models import LoadedTable, LoadProject
from sqlbuild.executor.loads.types import TableHeard
from sqlbuild.executor.run.models import ModelExecutionResult
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.main._rows_reporter import rows_reporter
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.runtime.contracts.types import ExecutionResourceKind


def execute_build_load_node(
    *,
    entry: LoadPlanEntry,
    plan: PlanOutput,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    connection: Any,
    runtime: BuildRuntimeParams,
    callbacks: BuildCallbacks,
    on_table: TableHeard | None = None,
) -> LoadExecutionResult:
    """Run `entry`'s load as one load result; the node boundary fails it when it raises."""

    if callbacks.on_progress is not None:
        callbacks.on_progress(f"load: {entry.name}")
    if callbacks.on_node_start is not None:
        callbacks.on_node_start(name=entry.name, resource_kind=ExecutionResourceKind.LOAD)
    if entry.privilege_refusal is not None:
        return refused_load(
            refusal=entry.privilege_refusal,
            source_name=entry.name,
            loader_name="",
            target=entry.name,
            resource_kind=ExecutionResourceKind.LOAD,
        )
    start: float = time.monotonic()
    tables: tuple[LoadedTable, ...] = run_load(
        entry=entry,
        project=LoadProject(*runtime.load_projects[entry.name]),
        source_map=plan.source_map,
        adapter=adapter,
        connection_config=load_config(
            adapter=adapter,
            connection_config=connection_config,
            loader_connection_config=runtime.loader_connection_config,
        ),
        base_connection=connection,
        database=runtime.resolved_loader_location[0],
        on_rows=rows_reporter(
            on_rows_written=callbacks.on_rows_written, label=f"load:{entry.name}"
        ),
        on_table=on_table,
    )
    failures: list[str] = [f"{table.table}: {table.error}" for table in tables if table.error]
    fields: dict[str, Any] = {
        "source_name": entry.name,
        "loader_name": "",
        "target": entry.name,
        "resource_kind": ExecutionResourceKind.LOAD,
        "rows_affected": sum(table.rows or 0 for table in tables),
        "duration_ms": int((time.monotonic() - start) * 1000),
        "result_payload": [_table_report(table=table) for table in tables],
        "result_metadata": {"tables": [table.table for table in tables]},
        "warning_messages": tuple(chain.from_iterable(table.warnings for table in tables)),
    }
    if failures:
        return failed_result(
            LoadExecutionResult,
            reason="\n".join(failures),
            code=BUILD_WORKER_FAILED_CODE,
            **fields,
        )
    return LoadExecutionResult(status=ExecutionStatus.SUCCESS, **fields)


def sink_delivers(
    *, key: CompiledObjectKey, indexes: BuildIndexes, models: Sequence[ModelExecutionResult]
) -> bool:
    """Whether sink `key` delivers: its model built or wasn't run, or kept for a selected sink."""

    entry: SinkPlanEntry = indexes.sink_entries_by_key[key]
    if entry.reason is not None:
        return False
    model: ModelExecutionResult | None = next(
        (result for result in models if result.model_name == entry.model), None
    )
    return (
        model is None
        or model.status == ExecutionStatus.SUCCESS
        or (entry.explicit and model.status == ExecutionStatus.SKIPPED)
    )


def execute_build_sink_node(
    *,
    entry: SinkPlanEntry,
    warehouse: tuple[BaseAdapter, dict[str, object], Any],
    build: tuple[BuildRuntimeParams, BuildCallbacks],
) -> LoadExecutionResult:
    """Deliver `entry`'s model table through SQLLoad; a refused sink or a failed run fails."""

    adapter, connection_config, connection = warehouse
    runtime, callbacks = build
    if callbacks.on_node_start is not None:
        callbacks.on_node_start(name=entry.name, resource_kind=ExecutionResourceKind.SINK)
    project: str
    session: str
    destination: str
    opened: tuple[str, str, dict[str, object]] | None
    project, session, destination, opened = runtime.sink_projects[entry.name]
    if entry.privilege_refusal is not None:
        return refused_load(
            refusal=entry.privilege_refusal,
            source_name=entry.name,
            loader_name="",
            target=destination,
            resource_kind=ExecutionResourceKind.SINK,
            result_metadata={"destination": destination, "reload": entry.reload},
        )
    start: float = time.monotonic()
    tables: tuple[LoadedTable, ...]
    try:
        with sink_destination_sessions(
            destination=opened, warehouse=(adapter, connection_config)
        ) as written:
            tables = run_sink(
                project=project,
                sessions={
                    **load_sessions(
                        session=session,
                        adapter=adapter,
                        connection_config=connection_config,
                        base_connection=connection,
                        database=runtime.default_database,
                        loads=SOURCE_LOADS,
                        stages=False,
                    ),
                    **written,
                },
                reload=entry.reload,
                on_rows=rows_reporter(
                    on_rows_written=callbacks.on_rows_written, label=f"sink:{entry.name}"
                ),
            )
    except RuntimeError as error:
        tables = (LoadedTable(entry.model, None, str(error), (), retryable=False),)
    errors: list[str] = [table.error for table in tables if table.error]
    fields: dict[str, Any] = {
        "source_name": entry.name,
        "loader_name": "",
        "target": destination,
        "resource_kind": ExecutionResourceKind.SINK,
        "rows_affected": None if errors else sum(table.rows or 0 for table in tables),
        "duration_ms": int((time.monotonic() - start) * 1000),
        "result_metadata": {"destination": destination, "reload": entry.reload},
        "warning_messages": tuple(chain.from_iterable(table.warnings for table in tables)),
    }
    if errors:
        return failed_result(
            LoadExecutionResult, reason="\n".join(errors), code=BUILD_WORKER_FAILED_CODE, **fields
        )
    return LoadExecutionResult(status=ExecutionStatus.SUCCESS, **fields)


def table_sources(
    *, load: str, source_map: Mapping[str, SourceEntry]
) -> dict[str, tuple[CompiledObjectKey, ...]]:
    """The sources `load` fills, by the table each reads as the load requires it."""

    sources: dict[str, list[CompiledObjectKey]] = {}
    for name, source in source_map.items():
        if source.load == load:
            sources.setdefault(source.table or name, []).append(
                CompiledObjectKey(resource_type=CompiledResourceType.SOURCE, name=name)
            )
    return {table: tuple(keys) for table, keys in sources.items()}


def table_reporter(
    *,
    load: str,
    source_map: Mapping[str, SourceEntry],
    report: Callable[[CompiledObjectKey], None],
) -> TableHeard:
    """Report the sources of each table `load` loads, from SQLLoad's thread; failed ones wait."""

    sources: dict[str, tuple[CompiledObjectKey, ...]] = table_sources(
        load=load, source_map=source_map
    )

    def finished(*, table: str, rows: int | None, error: str | None, required: list[str]) -> None:
        del table, rows
        if error is not None:
            return
        for source in chain.from_iterable(sources.get(name, ()) for name in required):
            report(source)

    return finished


def record_build_load_result(
    *,
    result: LoadExecutionResult,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    connection: Any,
    runtime: BuildRuntimeParams,
) -> LoadExecutionResult:
    """Record a load's or sink's node result row in `loader_schema`, finished or failed."""

    with (
        CostContext.resource_scope(
            resource_type=result.resource_kind.value,
            resource_name=result.source_name,
            phase="finalize",
        ),
        loader_bookkeeping(
            adapter=adapter,
            connections=(connection_config, connection, runtime.loader_connection_config),
            location=runtime.resolved_loader_location,
            default_location=(runtime.default_database, runtime.default_schema),
            target_config=runtime.target_config,
        ) as (_, result_store),
    ):
        return persist_load_result(result_store=result_store, result=result, run_id=runtime.run_id)


def own_failure_or_recorded(
    *, result: LoadExecutionResult, recorded: LoadExecutionResult
) -> LoadExecutionResult:
    """`recorded`, unless recording failed `result` that had already failed: then its own error."""

    if result.status != ExecutionStatus.FAILED or recorded.failure is result.failure:
        return recorded
    return replace(
        result,
        warning_messages=(
            *result.warning_messages,
            f"Its node result row was not recorded: {recorded.error_message}",
        ),
    )


def skipped_build_load_result(*, key: CompiledObjectKey, reason: str) -> LoadExecutionResult:
    """The result of the load `key` when `reason`, such as a failure upstream, stops it."""

    return LoadExecutionResult(
        source_name=key.name,
        loader_name="",
        status=ExecutionStatus.SKIPPED,
        target=key.name,
        resource_kind=ExecutionResourceKind.LOAD,
        rows_affected=0,
        skip_mode=SkipMode.HARD,
        skip_reason=reason,
    )


def _table_report(*, table: LoadedTable) -> dict[str, object]:
    return {
        "table": table.table,
        "rows": table.rows,
        "error": table.error,
        "changes": list(table.changes),
        "retryable": table.retryable,
    }


def verdict_load_skip(
    *, source: SourceEntry, key: CompiledObjectKey, verdicts: BuildVerdicts
) -> LoadExecutionResult | None:
    """`source`'s skipped load: hard when its loader is off target, else as `verdicts` hold it."""

    off_target: str | None = None if source.loader is None else verdicts.off_target(source.loader)
    if off_target is not None:
        return skipped_load_result(source=source, reason=off_target, mode=SkipMode.HARD)
    skip: tuple[str, str, str] | None = verdicts.skip(key)
    if skip is None:
        return None
    return replace(
        skipped_load_result(source=source, reason=skip[0], mode=SkipMode(skip[1])),
        skipped_because_of=skip[2],
    )
