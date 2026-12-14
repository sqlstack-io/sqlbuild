"""What a load lacked when the warehouse refuses one of its statements for privileges."""

from __future__ import annotations

from sqlbuild.executor.load_sessions.constants import PRIVILEGE_FRAGMENTS, PRIVILEGE_SQLSTATE
from sqlbuild.executor.load_sessions.exceptions import LoadPrivilegeError
from sqlbuild.executor.load_sessions.main._load_identity import load_identity


def privilege_failure(
    *,
    error: BaseException,
    connection_config: dict[str, object],
    table: str | None,
    sql: str | None = None,
) -> LoadPrivilegeError | None:
    """`error` restated when the warehouse refused a load statement for privileges, else `None`."""

    if isinstance(error, LoadPrivilegeError):
        return _with_table(error=error, table=table)
    statement: object = sql if sql is not None else getattr(error, "failed_sql", None)
    text: str = str(error).strip()
    if not isinstance(statement, str) or (
        getattr(error, "sqlstate", None) != PRIVILEGE_SQLSTATE
        and not any(fragment in text.lower() for fragment in PRIVILEGE_FRAGMENTS)
    ):
        return None
    restated: LoadPrivilegeError = LoadPrivilegeError(
        refusal=text or type(error).__name__,
        identity=load_identity(connection_config=connection_config),
        table=table,
        statement=" ".join(statement.split()),
    )
    restated.__cause__ = error
    return restated


def _with_table(*, error: LoadPrivilegeError, table: str | None) -> LoadPrivilegeError | None:
    """`error` naming `table` when it names none yet; `None` to keep it as it is."""

    if error.table is not None or table is None:
        return None
    restated: LoadPrivilegeError = LoadPrivilegeError(
        refusal=error.refusal, identity=error.identity, table=table, statement=error.statement
    )
    restated.__cause__ = error.__cause__
    return restated
