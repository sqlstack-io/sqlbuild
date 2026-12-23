"""Build-scheduler adapter for load and sink nodes: one SQLLoad run each, or its skip."""

from __future__ import annotations

import os
import time
from collections.abc import Callable, Iterator, Mapping, Sequence
from contextlib import ExitStack, contextmanager
from dataclasses import replace
from datetime import UTC, datetime
from itertools import chain
from typing import Any

from sqlbuild._native import (
    BuildVerdicts,
    CompiledObjectKey,
    CompiledResourceType,
    CostContext,
    LoadPlanEntry,
    PlanOutput,
    PlanWarning,
    SinkPlanEntry,
    SourceEntry,
    WarningSeverity,
    sqlload_sink_collisions,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.constants import DUCKDB_DATABASE_KEY
from sqlbuild.adapter.contract.types import BuiltinAdapter
from sqlbuild.compiler.python_nodes.types import SkipMode
from sqlbuild.executor.build.constants import BUILD_SINK_COLLISION_CODE, BUILD_WORKER_FAILED_CODE
from sqlbuild.executor.build.models import BuildCallbacks, BuildIndexes, BuildRuntimeParams
from sqlbuild.executor.load.main._loader_bookkeeping import loader_bookkeeping
from sqlbuild.executor.load.main._skipped_result import skipped_load_result
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.load_privileges.main._refused_load import refused_load
from sqlbuild.executor.load_sessions.constants import SOURCE_LOADS
from sqlbuild.executor.load_sessions.main._load_config import load_config
from sqlbuild.executor.loads.classes.committed_rows import CommittedRows
from sqlbuild.executor.loads.constants import (
    NO_WINDOW,
    SINK_COLLISION,
    SINK_COLLISION_HELP,
    SINK_SPELLING_COLLISION,
    SINK_SPELLING_COLLISION_HELP,
)
from sqlbuild.executor.loads.exceptions import SinkDestinationError
from sqlbuild.executor.loads.main._load_sessions import load_sessions
from sqlbuild.executor.loads.main._persist_load_result import persist_load_result
from sqlbuild.executor.loads.main._routes_summary import routes_summary
from sqlbuild.executor.loads.main._run_load import run_load
from sqlbuild.executor.loads.main._run_sink import run_sink
from sqlbuild.executor.loads.main._sink_destination_sessions import sink_destination_sessions
from sqlbuild.executor.loads.models import LoadedTable, LoadProject
from sqlbuild.executor.loads.types import SqlloadWindow, TableHeard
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
    """Run `entry`'s load as one load result, failed with SQLLoad's reason when it refuses."""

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
    committed: CommittedRows = CommittedRows(
        on_rows=rows_reporter(on_rows_written=callbacks.on_rows_written, label=f"load:{entry.name}")
    )
    tables: tuple[LoadedTable, ...]
    rows: int | None = None
    try:
        tables = run_load(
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
            on_rows=committed,
            on_table=on_table,
            run=(
                runtime.allow_type_change_rebuild,
                run_window(runtime=runtime) if entry.cursor else NO_WINDOW,
            ),
        )
        rows = sum(table.rows or 0 for table in tables)
    except RuntimeError as error:
        if not str(error):
            raise
        tables = (LoadedTable(entry.name, None, str(error), (), retryable=False),)
        rows = committed.total or None
    failures: list[str] = [f"{table.table}: {table.error}" for table in tables if table.error]
    fields: dict[str, Any] = {
        "source_name": entry.name,
        "loader_name": "",
        "target": entry.name,
        "resource_kind": ExecutionResourceKind.LOAD,
        "rows_affected": rows,
        "duration_ms": int((time.monotonic() - start) * 1000),
        "result_payload": [_table_report(table=table) for table in tables],
        "result_metadata": {
            "tables": [table.table for table in tables],
            "route": routes_summary(tables=tables),
        },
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


def run_window(*, runtime: BuildRuntimeParams) -> SqlloadWindow:
    """The run's cursor window as SQLLoad's typed flags, for a load or sink that sets a cursor."""

    return (
        (_rfc3339(runtime.start_cursor_ts), _rfc3339(runtime.end_cursor_ts)),
        (
            None if runtime.start_cursor_int is None else str(runtime.start_cursor_int),
            None if runtime.end_cursor_int is None else str(runtime.end_cursor_int),
        ),
    )


def _rfc3339(value: datetime | None) -> str | None:
    """`value` as the RFC 3339 text SQLLoad reads, a naive time in UTC as the build reads it."""

    if value is None:
        return None
    return (value if value.tzinfo is not None else value.replace(tzinfo=UTC)).isoformat()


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

    runtime, callbacks = build
    if callbacks.on_node_start is not None:
        callbacks.on_node_start(name=entry.name, resource_kind=ExecutionResourceKind.SINK)
    project: str
    destination: str
    project, _, destination, _ = runtime.sink_projects[entry.name]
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
        with sink_sessions(name=entry.name, warehouse=warehouse, runtime=runtime) as sessions:
            tables = run_sink(
                node=f"sink:{entry.name}",
                project=project,
                sessions=sessions,
                reload=entry.reload,
                on_rows=rows_reporter(
                    on_rows_written=callbacks.on_rows_written, label=f"sink:{entry.name}"
                ),
                rebuild_allowed=runtime.allow_type_change_rebuild,
                window=run_window(runtime=runtime) if entry.windowed else NO_WINDOW,
            )
    except RuntimeError as error:
        if not str(error):
            raise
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


@contextmanager
def sink_sessions(
    *,
    name: str,
    warehouse: tuple[BaseAdapter, dict[str, object], Any],
    runtime: BuildRuntimeParams,
) -> Iterator[dict[str, dict[str, object]]]:
    """Sink `name`'s SQLLoad sessions: its model read on the build's warehouse, and its writer."""

    adapter, connection_config, connection = warehouse
    session: str
    opened: tuple[str, str, dict[str, object]] | None
    _, session, _, opened = runtime.sink_projects[name]
    with sink_destination_sessions(
        destination=opened, warehouse=(adapter, connection_config)
    ) as written:
        yield {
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
        }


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
        "route": table.route,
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


def colliding_sinks(
    *,
    entries: dict[CompiledObjectKey, SinkPlanEntry],
    warehouse: tuple[BaseAdapter, dict[str, object], Any],
    runtime: BuildRuntimeParams,
) -> dict[CompiledObjectKey, SinkPlanEntry]:
    """The delivering `entries` refused because their connections resolve them to one table."""

    delivering: dict[str, tuple[CompiledObjectKey, SinkPlanEntry]] = {
        entry.name: (key, entry)
        for key, entry in entries.items()
        if entry.reason is None
        and entry.privilege_refusal is None
        and entry.name in runtime.sink_projects
    }
    if len(delivering) <= 1:
        return {}
    collisions: list[tuple[tuple[str, str], str, tuple[tuple[str, str], tuple[str, str]] | None]]
    with ExitStack() as opened:
        sinks: list[tuple[tuple[str, str | None], str, dict[str, dict[str, object]]]] = []
        for name in delivering:
            try:
                sessions: dict[str, dict[str, object]] = opened.enter_context(
                    sink_sessions(name=name, warehouse=warehouse, runtime=runtime)
                )
            except SinkDestinationError:
                continue
            project, _, _, destination = runtime.sink_projects[name]
            sinks.append(((name, _connection_key(destination=destination)), project, sessions))
        collisions = sqlload_sink_collisions(sinks=sinks)
    reasons: dict[str, list[str]] = {}
    helps: dict[str, list[str]] = {}
    for (first, second), destination, spelled in collisions:
        for name, other, tables in (
            (first, second, spelled),
            (second, first, (spelled[1], spelled[0]) if spelled else None),
        ):
            reasons.setdefault(name, []).append(
                SINK_COLLISION.format(sink=name, other=other, destination=destination)
                if tables is None
                else SINK_SPELLING_COLLISION.format(
                    sink=name,
                    other=other,
                    spelled=tables[0][0],
                    table=tables[0][1],
                    other_spelled=tables[1][0],
                    other_table=tables[1][1],
                )
            )
            help_text: str = SINK_COLLISION_HELP if tables is None else SINK_SPELLING_COLLISION_HELP
            if help_text not in helps.setdefault(name, []):
                helps[name].append(help_text)
    refused: dict[CompiledObjectKey, SinkPlanEntry] = {}
    for name, messages in reasons.items():
        key, entry = delivering[name]
        refused[key] = replace(
            entry,
            privilege_refusal=PlanWarning(
                model_name=name,
                severity=WarningSeverity.ERROR,
                message="\n".join(messages),
                code=BUILD_SINK_COLLISION_CODE,
                help="; ".join(helps[name]),
            ),
        )
    return refused


def _connection_key(*, destination: tuple[str, str, dict[str, object]] | None) -> str | None:
    """The file a sink's DuckDB destination names, which keys its places as compile keys them."""

    if destination is None:
        return None
    _, kind, config = destination
    file: object = config.get(DUCKDB_DATABASE_KEY)
    if kind != BuiltinAdapter.DUCKDB.value or not isinstance(file, str):
        return None
    return os.path.realpath(file)
