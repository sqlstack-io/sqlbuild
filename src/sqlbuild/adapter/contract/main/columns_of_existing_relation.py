"""Columns of a relation the build knows exists, on a warehouse where every relation has one."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapter.contract.models import ColumnInfo


def columns_of_existing_relation(
    *, adapter: Any, connection: Any, database: str | None, schema: str | None, name: str
) -> tuple[ColumnInfo, ...]:
    """Read ``adapter.get_columns``; no columns means the relation is gone, which is an error."""

    columns: tuple[ColumnInfo, ...] = adapter.get_columns(
        connection=connection, database=database, schema=schema, name=name
    )
    if not columns:
        qualified: str = ".".join(part for part in (database, schema, name) if part)
        raise AdapterUserError(
            message=f"{adapter.adapter_name} relation {qualified} does not exist"
        )
    return columns
