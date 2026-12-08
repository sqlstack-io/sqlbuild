"""Register a Python function on one connection of an adapter that keeps them per connection."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import CompiledRelationLocation, FunctionPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.executor.build.models import FunctionExecutionResult
from sqlbuild.executor.functions.main._execute import execute_function
from sqlbuild.executor.scheduling.types import ExecutionStatus


def register_python_function(
    *, adapter: BaseAdapter, connection: Any, function_entry: FunctionPlanEntry
) -> FunctionExecutionResult:
    """Register `function_entry` on `connection` alone, or find it there already: no claim."""

    result: FunctionExecutionResult = execute_function(
        function_entry=function_entry,
        adapter=adapter,
        connection=connection,
        statement_recorder=StatementRecorder(),
        run_id="connection",
        query_change_tracking=False,
        schema_prepared=True,
    )
    if result.status == ExecutionStatus.SUCCESS or not _function_exists(
        adapter=adapter, connection=connection, function_entry=function_entry
    ):
        return result
    return FunctionExecutionResult(
        function_name=result.function_name,
        status=ExecutionStatus.SUCCESS,
        function_kind=result.function_kind,
        duration_ms=result.duration_ms,
    )


def _function_exists(
    *, adapter: BaseAdapter, connection: Any, function_entry: FunctionPlanEntry
) -> bool:
    """Whether the connection already sees the function."""

    destination: CompiledRelationLocation = function_entry.destination
    return bool(
        adapter.list_functions(
            connection=connection,
            database=destination.database,
            schemas=(destination.schema,) if destination.schema is not None else None,
            names=(destination.name,),
        )
    )
