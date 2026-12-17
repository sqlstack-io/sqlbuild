"""Give a staged table its declared nullability: nullable unless declared nullable false."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import ModelPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run.constants import RUN_NULL_IN_NOT_NULL_COLUMN_CODE


def apply_declared_nullability(
    *,
    adapter: BaseAdapter,
    connection: Any,
    entry: ModelPlanEntry,
    qualified: str,
    statement_recorder: StatementRecorder,
) -> None:
    """Refuse a NULL in a nullable false column, then store each declared column's nullability."""

    if not entry.contract_columns:
        return
    not_null: frozenset[str] = not_null_names(entry)
    _refuse_nulls(
        adapter=adapter,
        connection=connection,
        model=entry.name,
        qualified=qualified,
        columns=tuple(entry.not_null_columns),
    )
    adapter.apply_declared_nullability(
        connection=connection,
        destination=qualified,
        columns=tuple(column.name for column in entry.contract_columns),
        not_null=not_null,
        statement_recorder=statement_recorder,
    )


def _refuse_nulls(
    *,
    adapter: BaseAdapter,
    connection: Any,
    model: str,
    qualified: str,
    columns: tuple[str, ...],
) -> None:
    """Fail naming each nullable false column that holds a NULL, and how many rows hold one."""

    if not columns:
        return
    counts: tuple[object, ...] = tuple(
        adapter.execute(
            connection=connection,
            sql="SELECT "
            + ", ".join(
                f"SUM(CASE WHEN {adapter.render_identifier(column)} IS NULL THEN 1 ELSE 0 END)"
                for column in columns
            )
            + f" FROM {qualified}",
        ).fetchone()
    )
    found: list[str] = [
        f"{column} in {int(count)} rows"
        for column, count in zip(columns, counts, strict=True)
        if count
    ]
    if not found:
        return
    raise ExecutorInputError(
        f"model '{model}' produced NULL in columns declared nullable false "
        f"({', '.join(found)}). Nothing was written.",
        code=RUN_NULL_IN_NOT_NULL_COLUMN_CODE,
        help="filter or COALESCE the NULLs in the model's query, or remove nullable false",
    )


def not_null_names(entry: ModelPlanEntry) -> frozenset[str]:
    """The entry's nullable false columns, compared as the adapter compares column names."""

    return frozenset(column_name_key(name) for name in entry.not_null_columns)
