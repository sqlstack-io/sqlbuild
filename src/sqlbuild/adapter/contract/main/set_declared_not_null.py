"""Make a new table's declared nullable false columns NOT NULL with ANSI ALTER COLUMN."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.adapter.contract.models import ColumnInfo


def set_declared_not_null(
    *,
    adapter: Any,
    connection: Any,
    destination: str,
    columns: tuple[ColumnInfo, ...],
    not_null: frozenset[str],
    statement_recorder: StatementRecorder,
) -> None:
    """Run ``ALTER COLUMN ... SET NOT NULL`` for each of ``columns`` named in ``not_null``."""

    statements: tuple[str, ...] = tuple(
        f"ALTER TABLE {destination} ALTER COLUMN {adapter.render_identifier(column.name)} "
        "SET NOT NULL"
        for column in columns
        if column_name_key(column.name) in not_null
    )
    statement_recorder.record_many(statements)
    statement: str
    for statement in statements:
        adapter.execute(connection=connection, sql=statement)
