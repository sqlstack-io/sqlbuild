"""What a load lacked when the warehouse refuses one of its statements for privileges."""

from __future__ import annotations

from sqlbuild.executor.load_sessions.constants import PRIVILEGE_FRAGMENTS, PRIVILEGE_SQLSTATE
from sqlbuild.executor.load_sessions.exceptions import LoadPrivilegeError


def privilege_failure(
    *,
    error: BaseException,
    connection_config: dict[str, object],
    table: str | None,
    sql: str | None = None,
) -> LoadPrivilegeError | None:
    """`error` restated for a load when the warehouse refused it for privileges, else `None`."""

    if isinstance(error, LoadPrivilegeError):
        return None
    text: str = str(error)
    if getattr(error, "sqlstate", None) != PRIVILEGE_SQLSTATE and not any(
        fragment in text.lower() for fragment in PRIVILEGE_FRAGMENTS
    ):
        return None
    statement: object = sql if sql is not None else getattr(error, "failed_sql", None)
    identity: str | None = _identity(connection_config)
    lines: list[str] = [text.strip().splitlines()[0] if text.strip() else type(error).__name__]
    lines.append(f"  role: {identity}" if identity is not None else "  role: the connection's own")
    if table is not None:
        lines.append(f"  table: {table}")
    if isinstance(statement, str):
        lines.append(f"  statement: {' '.join(statement.split())}")
    lines.append(
        "  Loads write through the target's `loader_connection`, or its `connection` when it "
        "sets none. Set `loader_connection` to a connection whose role can write this table."
    )
    return LoadPrivilegeError("\n".join(lines))


def _identity(connection_config: dict[str, object]) -> str | None:
    """The role, else the user, a connection signs in as."""

    for key in ("role", "user"):
        value: object = connection_config.get(key)
        if isinstance(value, str) and value:
            return value
    return None
