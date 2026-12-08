"""Register a Python function on one connection of an adapter that keeps them per connection."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import FunctionPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.executor.build.models import FunctionExecutionResult
from sqlbuild.executor.functions.main._execute import execute_function


def register_python_function(
    *, adapter: BaseAdapter, connection: Any, function_entry: FunctionPlanEntry
) -> FunctionExecutionResult:
    """Register `function_entry` on `connection` alone: no schema change, fingerprint or claim."""

    return execute_function(
        function_entry=function_entry,
        adapter=adapter,
        connection=connection,
        statement_recorder=StatementRecorder(),
        run_id="connection",
        query_change_tracking=False,
        schema_prepared=True,
    )
