"""Give a staged table its declared nullability: nullable unless declared nullable false."""

from __future__ import annotations

from sqlbuild._native import ModelPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run._helpers.execution.schema import inspect_runtime_relation_schema
from sqlbuild.executor.run.constants import RUN_NULL_IN_NOT_NULL_COLUMN_CODE
from sqlbuild.executor.run.models import ModelMaterializationContext


def apply_declared_nullability(
    *,
    context: ModelMaterializationContext,
    database: str | None,
    schema: str | None,
    name: str,
    qualified: str,
    statement_recorder: StatementRecorder,
) -> None:
    """Refuse a NULL in a nullable false column, then store each declared column's nullability."""

    entry: ModelPlanEntry = context.entry
    declared: frozenset[str] = frozenset(
        column_name_key(column.name) for column in entry.contract_columns
    )
    if not declared:
        return
    adapter: BaseAdapter = context.adapter
    columns: tuple[ColumnInfo, ...] = tuple(
        column
        for column in inspect_runtime_relation_schema(
            adapter=adapter,
            connection=context.connection,
            database=database,
            schema=schema,
            name=name,
        )
        if column_name_key(column.name) in declared
    )
    not_null: frozenset[str] = frozenset(column_name_key(n) for n in entry.not_null_columns)
    _refuse_nulls(
        context=context,
        qualified=qualified,
        columns=tuple(column for column in columns if column_name_key(column.name) in not_null),
    )
    adapter.apply_declared_nullability(
        connection=context.connection,
        destination=qualified,
        columns=columns,
        not_null=not_null,
        statement_recorder=statement_recorder,
    )


def _refuse_nulls(
    *, context: ModelMaterializationContext, qualified: str, columns: tuple[ColumnInfo, ...]
) -> None:
    """Fail naming each nullable false column that holds a NULL, and how many rows hold one."""

    if not columns:
        return
    adapter: BaseAdapter = context.adapter
    counts: tuple[object, ...] = tuple(
        adapter.execute(
            connection=context.connection,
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
        f"model '{context.entry.name}' produced NULL in columns declared nullable false "
        f"({', '.join(found)}). The model's table was left as it was.",
        code=RUN_NULL_IN_NOT_NULL_COLUMN_CODE,
        help="filter or COALESCE the NULLs in the model's query, or remove nullable false",
    )
