"""Give a staged table its declared nullability: nullable unless declared nullable false."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import ModelPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapter.type_system.main.types_equal import types_equal
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run._helpers.validation.contracts import stored_declared_names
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
    refuse_declared_nulls(adapter=adapter, connection=connection, entry=entry, qualified=qualified)
    store_declared_nullability(
        adapter=adapter,
        connection=connection,
        entry=entry,
        qualified=qualified,
        statement_recorder=statement_recorder,
    )


def store_declared_nullability(
    *,
    adapter: BaseAdapter,
    connection: Any,
    entry: ModelPlanEntry,
    qualified: str,
    statement_recorder: StatementRecorder,
) -> None:
    """Store each declared column of a table whose NULLs were already refused as declared."""

    if not entry.contract_columns:
        return
    adapter.apply_declared_nullability(
        connection=connection,
        destination=qualified,
        columns=tuple(stored_declared_names(adapter=adapter, entry=entry).values()),
        not_null=not_null_names(entry),
        statement_recorder=statement_recorder,
    )


def refuse_declared_nulls(
    *, adapter: BaseAdapter, connection: Any, entry: ModelPlanEntry, qualified: str
) -> None:
    """Fail naming each nullable false column of a staged table that holds a NULL."""

    if not entry.not_null_columns:
        return
    stored: dict[str, str] = stored_declared_names(adapter=adapter, entry=entry)
    _refuse_nulls(
        adapter=adapter,
        connection=connection,
        model=entry.name,
        qualified=qualified,
        columns=tuple(stored[column_name_key(name)] for name in entry.not_null_columns),
    )


def match_target_nullability(
    *,
    adapter: BaseAdapter,
    connection: Any,
    entry: ModelPlanEntry,
    delta_qualified: str,
    delta_columns: tuple[ColumnInfo, ...],
    target_columns: tuple[ColumnInfo, ...],
    statement_recorder: StatementRecorder,
) -> tuple[ColumnInfo, ...]:
    """Give a delta's declared columns the target's stored nullability where their types differ."""

    if not entry.contract_columns:
        return delta_columns
    declared: frozenset[str] = frozenset(
        column_name_key(column.name) for column in entry.contract_columns
    )
    widened: tuple[str, ...] = _differing_columns(
        adapter=adapter, delta=delta_columns, target=target_columns, names=declared
    )
    if not widened:
        return delta_columns
    adapter.apply_declared_nullability(
        connection=connection,
        destination=delta_qualified,
        columns=widened,
        not_null=frozenset(),
        statement_recorder=statement_recorder,
    )
    widened_columns: tuple[ColumnInfo, ...] = adapter.describe_relation(
        connection=connection, relation=delta_qualified
    )
    narrowed: tuple[str, ...] = _differing_columns(
        adapter=adapter, delta=widened_columns, target=target_columns, names=not_null_names(entry)
    )
    if not narrowed:
        return widened_columns
    _refuse_nulls(
        adapter=adapter,
        connection=connection,
        model=entry.name,
        qualified=delta_qualified,
        columns=narrowed,
    )
    adapter.apply_declared_nullability(
        connection=connection,
        destination=delta_qualified,
        columns=narrowed,
        not_null=frozenset(column_name_key(name) for name in narrowed),
        statement_recorder=statement_recorder,
    )
    return adapter.describe_relation(connection=connection, relation=delta_qualified)


def _differing_columns(
    *,
    adapter: BaseAdapter,
    delta: tuple[ColumnInfo, ...],
    target: tuple[ColumnInfo, ...],
    names: frozenset[str],
) -> tuple[str, ...]:
    """The delta's columns among names whose type differs from the target's."""

    target_types: dict[str, str] = {column_name_key(column.name): column.type for column in target}
    return tuple(
        column.name
        for column in delta
        if column_name_key(column.name) in names
        and column_name_key(column.name) in target_types
        and not types_equal(
            left=target_types[column_name_key(column.name)],
            right=column.type,
            dialect=adapter.sql_analysis_dialect_name,
        )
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
                f"COUNT(CASE WHEN {adapter.render_identifier(column)} IS NULL THEN 1 END)"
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
