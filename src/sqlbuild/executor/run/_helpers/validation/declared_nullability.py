"""Give a staged table its declared nullability: nullable unless declared nullable false."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import ModelPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run._helpers.execution.schema import inspect_runtime_relation_schema
from sqlbuild.executor.run.constants import RUN_NULL_IN_NOT_NULL_COLUMN_CODE


def apply_declared_nullability(
    *,
    adapter: BaseAdapter,
    connection: Any,
    entry: ModelPlanEntry,
    database: str | None,
    schema: str | None,
    name: str,
    qualified: str,
    statement_recorder: StatementRecorder,
) -> None:
    """Refuse a NULL in a nullable false column, then store each declared column's nullability."""

    declared: frozenset[str] = frozenset(
        column_name_key(column.name) for column in entry.contract_columns
    )
    if not declared:
        return
    columns: tuple[ColumnInfo, ...] = tuple(
        column
        for column in inspect_runtime_relation_schema(
            adapter=adapter,
            connection=connection,
            database=database,
            schema=schema,
            name=name,
        )
        if column_name_key(column.name) in declared
    )
    not_null: frozenset[str] = not_null_names(entry)
    _refuse_nulls(
        adapter=adapter,
        connection=connection,
        model=entry.name,
        qualified=qualified,
        columns=tuple(column for column in columns if column_name_key(column.name) in not_null),
    )
    adapter.apply_declared_nullability(
        connection=connection,
        destination=qualified,
        columns=columns,
        not_null=not_null,
        statement_recorder=statement_recorder,
    )


def _refuse_nulls(
    *,
    adapter: BaseAdapter,
    connection: Any,
    model: str,
    qualified: str,
    columns: tuple[ColumnInfo, ...],
) -> None:
    """Fail naming each nullable false column that holds a NULL, and how many rows hold one."""

    if not columns:
        return
    counts: tuple[object, ...] = tuple(
        adapter.execute(
            connection=connection,
            sql="SELECT "
            + ", ".join(
                f"SUM(CASE WHEN {adapter.render_identifier(column.name)} IS NULL THEN 1 ELSE 0 END)"
                for column in columns
            )
            + f" FROM {qualified}",
        ).fetchone()
    )
    found: list[str] = [
        f"{column.name} in {int(count)} rows"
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
