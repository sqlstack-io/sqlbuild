from __future__ import annotations

from typing import Any

from sqlbuild._native import CostContext
from sqlbuild.adapters.databricks.classes.databricks_connection import _DatabricksConnection
from sqlbuild.runtime.observability.main.invocation_tags_scope import invocation_tags_scope


class _Cursor:
    def __init__(self) -> None:
        self.calls: list[dict[str, Any]] = []
        self.rowcount: int = -1

    def execute(self, sql: str, **kwargs: Any) -> None:
        self.calls.append({"sql": sql, **kwargs})

    def close(self) -> None:
        return None


class _RawConnection:
    def __init__(self) -> None:
        self.cursors: list[_Cursor] = []

    def cursor(self) -> _Cursor:
        self.cursors.append(_Cursor())
        return self.cursors[-1]


def test_given_a_run_when_databricks_executes_then_the_statement_carries_query_tags() -> None:
    raw: _RawConnection = _RawConnection()
    connection: _DatabricksConnection = _DatabricksConnection(raw)

    with (
        invocation_tags_scope(command="build", target="prod"),
        CostContext.scope(run_id="run-1", resource_type="model", resource_name="orders"),
    ):
        connection.execute("SELECT 1")
        connection.cursor().execute("SELECT 2", query_tags={"team": "finance"})

    assert raw.cursors[0].calls[0]["query_tags"] == {
        "app": "sqlbuild",
        "sqlbuild_command": "build",
        "sqlbuild_target": "prod",
        "sqlbuild_run_id": "run-1",
        "sqlbuild_resource_type": "model",
        "sqlbuild_resource_name": "orders",
        "sqlbuild_phase": "execute",
        "sqlbuild_attempt": "1",
    }
    assert raw.cursors[1].calls[0]["query_tags"] == {"team": "finance"}
