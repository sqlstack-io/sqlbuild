"""The standard information_schema query for one relation's columns."""

from __future__ import annotations


def information_schema_columns_sql(
    *, database: str | None, schema: str | None, name: str, guard: str = ""
) -> str:
    """Select ``name``'s column names and types in order, filtered further by ``guard``."""

    return (
        "SELECT column_name, data_type FROM information_schema.columns "
        f"WHERE table_name = {_string_literal(name)}"
        + (f" AND table_schema = {_string_literal(schema)}" if schema else "")
        + (f" AND table_catalog = {_string_literal(database)}" if database else "")
        + guard
        + " ORDER BY ordinal_position"
    )


def _string_literal(value: str) -> str:
    return "'" + value.replace("'", "''") + "'"
