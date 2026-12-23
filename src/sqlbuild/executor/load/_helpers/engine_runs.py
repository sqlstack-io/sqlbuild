"""What one loader's engine run is given and how its report becomes the loader's result."""

from __future__ import annotations

import json
import time
from collections.abc import Callable, Mapping
from itertools import chain
from typing import Any, cast

from sqlload_api import Context, literal_paths

from sqlbuild._native import DiscoveredLoaderFunction, SourceEntry, error_message
from sqlbuild.executor.build.constants import BUILD_WORKER_FAILED_CODE
from sqlbuild.executor.load._helpers.execution import load_resource_kind
from sqlbuild.executor.load._helpers.loader_windows import declared_cursor_type, loader_window
from sqlbuild.executor.load.classes.engine_loader_run import EngineLoaderRun
from sqlbuild.executor.load.classes.loader_context import LoaderContext
from sqlbuild.executor.load.constants import (
    HTTP_CONTEXT_CLIENTS,
    INTERMEDIATE_LOADER_NAMING,
    INTERMEDIATE_WRITE_STRATEGY,
    LOADER_NAMING,
    LOADER_READ_PHASE,
    LOADER_WRITE_PHASE,
    NATIVE_CURSOR_TYPE_PREFIX,
    NOT_CALLED,
    UNKNOWN_CURSOR_TYPE,
)
from sqlbuild.executor.load.models import (
    EngineLoaderInputs,
    LoaderCursorWindow,
    LoaderRunState,
    LoadExecutionResult,
    LoadRuntimeParams,
)
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.main._node_error_code import node_error_code
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.provider.main.runtime import invoke_with_providers
from sqlbuild.runtime.contracts.types import ExecutionResourceKind


def engine_run(
    *,
    source_entry: SourceEntry,
    loader_function: DiscoveredLoaderFunction,
    runtime: LoadRuntimeParams,
    sqlbuild: LoaderRunState,
    returned: object,
) -> EngineLoaderRun:
    """The loader's run: its compiled project and source with this run's destination and cursors."""

    project, declared = runtime.loader_projects[loader_function.name]
    schema: str | None = (
        source_entry.schema if source_entry.schema is not None else runtime.default_schema
    )

    def started(read: Mapping[str, Any]) -> tuple[Context, object]:
        context: LoaderContext = cast(
            LoaderContext,
            LoaderContext.from_read(
                _portable_cursor(read),
                logger=sqlbuild.logger,
                sqlbuild=sqlbuild,
                connection_name=read.get("connection"),
            ),
        )
        if returned is not NOT_CALLED:
            return context, returned
        return context, invoke_with_providers(
            function=loader_function.function, context=context, providers=runtime.providers
        )

    window: LoaderCursorWindow = loader_window(
        loader=loader_function.name,
        cursor=(
            loader_function.cursor_column,
            declared_cursor_type(source=source_entry, cursor_column=loader_function.cursor_column),
        ),
        window=(
            runtime.start_cursor_ts,
            runtime.end_cursor_ts,
            runtime.start_cursor_int,
            runtime.end_cursor_int,
        ),
        dialect=sqlbuild.adapter.adapter_name,
    )
    return EngineLoaderRun(
        inputs=EngineLoaderInputs(
            name=loader_function.name,
            project=project,
            source=json.dumps(
                _run_source(
                    declared=json.loads(declared),
                    function=(loader_function.name, loader_function.function),
                    destination=(schema, sqlbuild.destination_name),
                    naming=(
                        INTERMEDIATE_LOADER_NAMING
                        if load_resource_kind(source_entry) is ExecutionResourceKind.LOADER
                        else LOADER_NAMING
                    ),
                )
            ),
            reload=runtime.is_reload,
            window=window,
            rebuild_allowed=runtime.rebuild_allowed,
        ),
        start=started,
    )


def _portable_cursor(read: Mapping[str, Any]) -> Mapping[str, Any]:
    """`read` with a warehouse-native cursor read as untyped, so its bounds arrive typed."""

    cursor: Mapping[str, Any] = read.get("cursor") or {}
    if not str(cursor.get("column_type") or "").startswith(NATIVE_CURSOR_TYPE_PREFIX):
        return read
    return {**read, "cursor": {**cursor, "column_type": UNKNOWN_CURSOR_TYPE}}


def engine_result(
    *,
    report: Mapping[str, Any],
    run: EngineLoaderRun,
    source_entry: SourceEntry,
    sqlbuild: LoaderRunState,
    started_at: float,
) -> LoadExecutionResult:
    """The loader's result from its engine run's `report`: loaded, failed, or skipped."""

    tables: list[dict[str, Any]] = list(report["tables"])
    errors: list[str] = [] if run.skipped is not None else _table_errors(tables)
    rows: int = sum(table["rows"] or 0 for table in tables)
    fields: dict[str, Any] = {
        "source_name": source_entry.name,
        "loader_name": run.name,
        "target": sqlbuild.destination,
        "resource_kind": load_resource_kind(source_entry),
        "rows_affected": rows,
        "duration_ms": int((time.monotonic() - started_at) * 1000),
        "lifecycle_events": sqlbuild.statement_recorder.snapshot(),
        "result_metadata": {"changes": list(chain.from_iterable(t["changes"] for t in tables))},
        "warning_messages": tuple(chain.from_iterable(table["warnings"] for table in tables)),
    }
    if run.skipped is not None:
        return LoadExecutionResult(
            status=ExecutionStatus.SKIPPED,
            skip_mode=run.skipped.mode,
            skip_reason=run.skipped.reason,
            **fields,
        )
    if not errors:
        return LoadExecutionResult(status=ExecutionStatus.SUCCESS, **fields)
    read_error: BaseException | None = run.read_error
    if read_error is not None and not error_message(read_error).strip():
        return failed_result(
            LoadExecutionResult,
            reason=f"Loader {LOADER_READ_PHASE} failed",
            error=read_error,
            code=node_error_code(read_error),
            phase=LOADER_READ_PHASE,
            **fields,
        )
    phase: str = LOADER_WRITE_PHASE if read_error is None else LOADER_READ_PHASE
    return failed_result(
        LoadExecutionResult,
        reason=f"Loader {phase} failed: " + "\n".join(errors),
        code=BUILD_WORKER_FAILED_CODE if read_error is None else node_error_code(read_error),
        phase=phase,
        **fields,
    )


def _table_errors(tables: list[dict[str, Any]]) -> list[str]:
    return [table["error"] for table in tables if table["error"]]


def _run_source(
    *,
    declared: dict[str, Any],
    function: tuple[str, Callable[..., object]],
    destination: tuple[str | None, str],
    naming: str,
) -> dict[str, Any]:
    """The loader's compiled source with this run's destination, default naming and http paths."""

    name, callable_ = function
    schema, table_name = destination
    settings: dict[str, Any] = declared["settings"]
    settings["table_name"] = table_name
    settings.setdefault("naming", naming)
    if schema is not None:
        settings["destination_schema"] = schema
    settings["tables"][name].setdefault("write_strategy", INTERMEDIATE_WRITE_STRATEGY)
    paths: dict[str, Any] | None = literal_paths(callable_, context_clients=HTTP_CONTEXT_CLIENTS)
    return {**declared, "http_paths": {} if paths is None else {name: paths}}
