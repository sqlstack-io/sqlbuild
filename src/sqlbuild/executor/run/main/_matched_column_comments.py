"""Match described columns to the columns a relation has."""

from __future__ import annotations

from sqlbuild.adapter.contract.main.is_quoted_identifier import is_quoted_identifier


def matched_column_comments(
    *,
    comments: tuple[tuple[str, str | None], ...],
    columns: tuple[str, ...],
    live: bool,
    clears: bool,
) -> tuple[tuple[str, str | None], ...]:
    """Comments of `columns`: quoted ones by exact spelling, others ignoring case."""

    by_key: dict[str, tuple[str, str | None]] = {
        name.casefold(): (name, text) for name, text in comments
    }
    by_key.update({name: (name, text) for name, text in comments})
    exact: dict[str, str | None] = dict(comments)
    matched: list[tuple[str, str | None]] = []
    column: str
    for column in columns:
        quoted: bool = is_quoted_identifier(column)
        stored, text = (
            (column, exact.get(column[1:-1], exact.get(column)))
            if quoted
            else by_key.get(column, by_key.get(column.casefold(), (column, None)))
        )
        if text is not None or clears:
            matched.append((column if live or quoted else stored, text))
    return tuple(matched)
