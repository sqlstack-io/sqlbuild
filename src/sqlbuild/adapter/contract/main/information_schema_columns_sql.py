"""The standard information_schema query for one relation's columns."""

from __future__ import annotations


def information_schema_columns_sql(
    *,
    database: str | None,
    schema: str | None,
    name: str,
    guard: str = "",
    uppercase_catalog: bool = False,
    numeric_detail: bool = False,
    character_detail: bool = False,
) -> str:
    """Select ``name``'s columns in order, with numeric or text detail on request."""

    def word(text: str) -> str:
        return text.upper() if uppercase_catalog else text

    detail: str = (
        f", {word('numeric_precision')}, {word('numeric_scale')}" if numeric_detail else ""
    ) + (f", {word('character_maximum_length')}" if character_detail else "")
    return (
        f"SELECT {word('column_name')}, {word('data_type')}{detail} "
        f"FROM {word('information_schema.columns')} "
        f"WHERE {word('table_name')} = {_string_literal(name)}"
        + (f" AND {word('table_schema')} = {_string_literal(schema)}" if schema else "")
        + (f" AND {word('table_catalog')} = {_string_literal(database)}" if database else "")
        + guard
        + f" ORDER BY {word('ordinal_position')}"
    )


def _string_literal(value: str) -> str:
    return "'" + value.replace("'", "''") + "'"
