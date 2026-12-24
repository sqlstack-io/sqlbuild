"""Refuse text a cast to a stored or declared type would silently cut or change."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.errors.contracts.exceptions import ExecutorInputError


def refuse_altered_text(
    *,
    adapter: BaseAdapter,
    connection: Any,
    qualified: str,
    columns: tuple[ColumnInfo, ...],
) -> None:
    """Fail naming the first column of `qualified` holding text its target type would alter."""

    if adapter.altered_text_probe_sql is None:
        return
    column: ColumnInfo
    for column in columns:
        row: tuple[object, ...] | None = adapter.execute(
            connection=connection,
            sql=adapter.altered_text_probe_sql.format(
                column=adapter.render_identifier(column.name),
                relation=qualified,
                target=column.type,
            ),
        ).fetchone()
        if row is not None:
            raise ExecutorInputError(
                f"column '{column.name}' holds text that {column.type} would cut or change, "
                f"such as {str(row[0])[:60]!r}; widen the column or its declared type, "
                "or run a full refresh"
            )
