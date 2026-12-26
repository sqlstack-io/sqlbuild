"""SQL Server comments: `MS_Description` extended properties on a relation and its columns."""

from __future__ import annotations

from sqlbuild.adapter.contract.constants import (
    MIN_QUOTED_IDENTIFIER_LENGTH,
    QUOTED_IDENTIFIER_DELIMITER,
)
from sqlbuild.adapter.contract.models import RelationComments

_PROPERTY: str = "N'MS_Description'"
_DATABASE_QUALIFIED_PARTS: int = 3


def render_relation_comments(*, destination: str, comments: RelationComments) -> tuple[str, ...]:
    """One batch per described part that adds, updates or (on clears) drops its description."""

    parts: list[str] = destination.split(".")
    names: list[str] = [_unbracketed(part) for part in parts]
    catalog: str = f"{parts[-3]}.sys" if len(parts) >= _DATABASE_QUALIFIED_PARTS else "sys"
    declare: str = "" if len(parts) > 1 else "DECLARE @schema sysname = SCHEMA_NAME(); "
    relation: str = (
        f"@level0type = N'SCHEMA', @level0name = "
        f"{_literal(names[-2]) if len(parts) > 1 else '@schema'}, "
        f"@level1type = N'{'VIEW' if comments.is_view else 'TABLE'}', "
        f"@level1name = {_literal(names[-1])}"
    )
    described: list[tuple[str | None, str | None]] = []
    if comments.table is not None or comments.clears:
        described.append((None, comments.table))
    described.extend(
        (column, text) for column, text in comments.columns if text is not None or comments.clears
    )
    return tuple(
        declare
        + _property_batch(
            destination=destination, catalog=catalog, relation=relation, column=column, text=text
        )
        for column, text in described
    )


def _property_batch(
    *, destination: str, catalog: str, relation: str, column: str | None, text: str | None
) -> str:
    object_id: str = f"OBJECT_ID({_literal(destination)})"
    minor_id: str = "0"
    levels: str = relation
    if column is not None:
        minor_id = (
            f"(SELECT column_id FROM {catalog}.columns "
            f"WHERE object_id = {object_id} AND name = {_literal(column)})"
        )
        levels = f"{relation}, @level2type = N'COLUMN', @level2name = {_literal(column)}"
    exists: str = (
        f"IF EXISTS (SELECT 1 FROM {catalog}.extended_properties WHERE class = 1 "
        f"AND major_id = {object_id} AND minor_id = {minor_id} AND name = {_PROPERTY})"
    )
    if text is None:
        return f"{exists} EXEC {catalog}.sp_dropextendedproperty @name = {_PROPERTY}, {levels}"
    arguments: str = f"@name = {_PROPERTY}, @value = {_literal(text)}, {levels}"
    return (
        f"{exists} EXEC {catalog}.sp_updateextendedproperty {arguments} "
        f"ELSE EXEC {catalog}.sp_addextendedproperty {arguments}"
    )


def _literal(text: str) -> str:
    return "N'" + text.replace("'", "''") + "'"


def _unbracketed(part: str) -> str:
    """A name part as the extended-property procedures take it: without its `[...]` or `"..."`."""

    if part.startswith("[") and part.endswith("]"):
        return part[1:-1].replace("]]", "]")
    quote: str = QUOTED_IDENTIFIER_DELIMITER
    inner: str = part[1:-1]
    if (
        len(part) >= MIN_QUOTED_IDENTIFIER_LENGTH
        and part[0] == part[-1] == quote
        and quote not in inner.replace(quote * 2, "")
    ):
        return inner.replace(quote * 2, quote)
    return part
