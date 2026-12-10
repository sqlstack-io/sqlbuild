"""Match described columns to the columns a relation has."""

from __future__ import annotations


def matched_column_comments(
    *,
    comments: tuple[tuple[str, str | None], ...],
    columns: tuple[str, ...],
    live: bool,
    clears: bool,
) -> tuple[tuple[str, str | None], ...]:
    """Comments of `columns`, matched ignoring case, named as listed when `live`; NULL on clears."""

    by_key: dict[str, tuple[str, str | None]] = {
        name.casefold(): (name, text) for name, text in comments
    }
    by_key.update({name: (name, text) for name, text in comments})
    matched: list[tuple[str, str | None]] = []
    column: str
    for column in columns:
        stored, text = by_key.get(column, by_key.get(column.casefold(), (column, None)))
        if text is not None or clears:
            matched.append((column if live else stored, text))
    return tuple(matched)
