"""Build-scheduler adapter for load nodes: one SQLLoad run of a load's tables, or its skip."""

from __future__ import annotations

import queue
import time
from collections.abc import Iterator, Mapping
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
    SourceEntry,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.compiler.python_nodes.types import SkipMode
from sqlbuild.executor.build.constants import BUILD_WORKER_FAILED_CODE
from sqlbuild.executor.build.models import (
    BuildCallbacks,
    BuildRuntimeParams,
    FinishedTable,
    NodeCompletion,
)
from sqlbuild.executor.load.main._loader_bookkeeping import loader_bookkeeping
from sqlbuild.executor.load.main._skipped_result import skipped_load_result
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.load_privileges.main._refused_load import refused_load
from sqlbuild.executor.load_sessions.main._load_config import load_config
from sqlbuild.executor.loads.main._persist_load_result import persist_load_result
from sqlbuild.executor.loads.main._run_load import run_load
from sqlbuild.executor.loads.models import LoadedTable, LoadProject
from sqlbuild.executor.loads.types import TableHeard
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
    *, load: str, source_map: Mapping[str, SourceEntry], completions: queue.Queue[NodeCompletion]
) -> TableHeard:
    """Queue each table `load` finishes for the sources reading it, from SQLLoad's thread."""

    sources: dict[str, tuple[CompiledObjectKey, ...]] = table_sources(
        load=load, source_map=source_map
    )

    def finished(*, table: str, rows: int | None, error: str | None, required: list[str]) -> None:
        del table, rows
        for source in chain.from_iterable(sources.get(name, ()) for name in required):
            completions.put(NodeCompletion(key=source, table=FinishedTable(error=error)))

    return finished


def finished_tables(
    completions: queue.Queue[NodeCompletion],
) -> Iterator[tuple[CompiledObjectKey, str | None]]:
    """Each source whose table a load finished in a serial build, with the table's error."""

    while True:
        try:
            completion: NodeCompletion = completions.get_nowait()
        except queue.Empty:
            return
        if completion.table is not None:
            yield completion.key, completion.table.error


def record_build_load_result(
    *,
    result: LoadExecutionResult,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    connection: Any,
    runtime: BuildRuntimeParams,
) -> LoadExecutionResult:
    """Record the load's node result row in `loader_schema`, whether the load finished or failed."""

    with (
        CostContext.resource_scope(
            resource_type="load", resource_name=result.source_name, phase="finalize"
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
