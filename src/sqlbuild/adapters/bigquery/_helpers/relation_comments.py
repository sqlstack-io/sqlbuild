"""BigQuery statements that give a table or view its descriptions."""

from __future__ import annotations

from collections.abc import Callable

from sqlbuild.adapter.contract.models import RelationComments


def bigquery_comment_statements(
    *,
    destination: str,
    comments: RelationComments,
    literal: Callable[[str], str],
    identifier: Callable[[str], str],
) -> tuple[str, ...]:
    """The relation's description, then every column's in one `ALTER`; clears set NULL."""

    kind: str = "VIEW" if comments.is_view else "TABLE"
    statements: list[str] = []
    if comments.table is not None or comments.clears:
        statements.append(
            f"ALTER {kind} {destination} SET OPTIONS (description = "
            f"{_text(literal=literal, text=comments.table)})"
        )
    changes: list[str] = [
        f"ALTER COLUMN {identifier(column)} SET OPTIONS (description = "
        f"{_text(literal=literal, text=text)})"
        for column, text in comments.columns
        if text is not None or comments.clears
    ]
    if changes:
        statements.append(f"ALTER {kind} {destination} " + ", ".join(changes))
    return tuple(statements)


def _text(*, literal: Callable[[str], str], text: str | None) -> str:
    return "NULL" if text is None else literal(text)
