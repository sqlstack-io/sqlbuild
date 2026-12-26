"""Refuse text a cast to a stored or declared type would silently cut or change."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run.constants import FIXED_LENGTH_TEXT_BASES


def refuse_altered_text(
    *,
    adapter: BaseAdapter,
    connection: Any,
    qualified: str,
    columns: tuple[tuple[ColumnInfo, str], ...],
    collations: Mapping[str, str] | None = None,
) -> None:
    """Fail naming the first column of `qualified` holding text its target type would alter."""

    if adapter.altered_text_probe_sql is None:
        return
    column: ColumnInfo
    target: str
    for column, target in columns:
        quoted: str = adapter.render_identifier(column.name)
        collation: str | None = (collations or {}).get(column_name_key(column.name))
        row: tuple[object, ...] | None = adapter.execute(
            connection=connection,
            sql=adapter.altered_text_probe_sql.format(
                column=quoted,
                collate=f" COLLATE {collation}" if collation else "",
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


def target_text_collations(
    *, adapter: BaseAdapter, connection: Any, target_qualified: str, delta_qualified: str
) -> tuple[dict[str, str], frozenset[str]]:
    """Each target char or varchar column's collation, and those whose delta text is recoded."""

    target: dict[str, tuple[str, object]] = _text_collations(
        adapter=adapter, connection=connection, qualified=target_qualified
    )
    if not target:
        return {}, frozenset()
    delta: dict[str, tuple[str, object]] = _text_collations(
        adapter=adapter, connection=connection, qualified=delta_qualified
    )
    return (
        {key: collation for key, (collation, _) in target.items()},
        frozenset(
            key for key, (_, page) in target.items() if key in delta and delta[key][1] != page
        ),
    )


def refuse_recoded_text(
    *,
    adapter: BaseAdapter,
    connection: Any,
    target_qualified: str,
    delta_qualified: str,
    pairs: tuple[tuple[ColumnInfo, str], ...],
) -> None:
    """Refuse delta text a same-typed target column's code page would change on insert."""

    collations: dict[str, str]
    recoded: frozenset[str]
    collations, recoded = target_text_collations(
        adapter=adapter,
        connection=connection,
        target_qualified=target_qualified,
        delta_qualified=delta_qualified,
    )
    refuse_altered_text(
        adapter=adapter,
        connection=connection,
        qualified=delta_qualified,
        columns=tuple(pair for pair in pairs if column_name_key(pair[0].name) in recoded),
        collations=collations,
    )


def _text_collations(
    *, adapter: BaseAdapter, connection: Any, qualified: str
) -> dict[str, tuple[str, object]]:
    if adapter.text_collations_sql is None:
        return {}
    rows: list[Any] = adapter.execute(
        connection=connection,
        sql=adapter.text_collations_sql.format(relation=qualified.replace("'", "''")),
    ).fetchall()
    return {column_name_key(str(row[0])): (str(row[1]), row[2]) for row in rows}


def _fixed_length(type_sql: str) -> bool:
    return type_sql.split("(", 1)[0].strip().lower() in FIXED_LENGTH_TEXT_BASES
