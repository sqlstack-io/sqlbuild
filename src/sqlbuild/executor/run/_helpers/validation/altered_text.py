"""Refuse text a cast to a stored or declared type would silently cut or change."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run.constants import FIXED_LENGTH_TEXT_BASES


def refuse_altered_text(
    *,
    adapter: BaseAdapter,
    connection: Any,
    qualified: str,
    columns: tuple[tuple[ColumnInfo, str], ...],
) -> None:
    """Fail naming the first column of `qualified` holding text its target type would alter."""

    if adapter.altered_text_probe_sql is None:
        return
    column: ColumnInfo
    target: str
    for column, target in columns:
        quoted: str = adapter.render_identifier(column.name)
        row: tuple[object, ...] | None = adapter.execute(
            connection=connection,
            sql=adapter.altered_text_probe_sql.format(
                column=quoted,
                source=(
                    f"RTRIM({quoted})"
                    if _fixed_length(column.type) or _fixed_length(target)
                    else quoted
                ),
                relation=qualified,
                target=target,
            ),
        ).fetchone()
        if row is not None:
            raise ExecutorInputError(
                f"column '{column.name}' holds text that {target} would cut or change, "
                f"such as {str(row[0])[:60]!r}; widen the column or its declared type, "
                "or run a full refresh"
            )


def _fixed_length(type_sql: str) -> bool:
    return type_sql.split("(", 1)[0].strip().lower() in FIXED_LENGTH_TEXT_BASES
