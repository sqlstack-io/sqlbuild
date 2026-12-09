"""The warehouse principal a connection runs as."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.models import QueryResult


def current_warehouse_user(*, adapter: Any, connection: Any) -> str | None:
    """Read the session's user through the expression the runs table records; None without one."""

    expression: str | None = adapter.render_current_warehouse_user()
    if expression is None:
        return None
    result: QueryResult = adapter.query(connection=connection, sql=f"SELECT {expression}", limit=1)
    value: object | None = result.rows[0][0] if result.rows else None
    return None if value is None else str(value)
