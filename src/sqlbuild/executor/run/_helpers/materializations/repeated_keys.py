"""Settle a key repeated in one incremental batch: refuse it, or keep each key's newest row."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import IncrementalMode, IncrementalStrategy, ModelPlanEntry, TableType
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapter.relations.main.resolve_qualified_name_parts import (
    resolve_qualified_name_parts,
)
from sqlbuild.adapter.relations.main.resolve_relation_location_qualified_name import (
    resolve_relation_location_qualified_name,
)
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run._helpers.execution.schema import inspect_runtime_relation_schema
from sqlbuild.executor.run._helpers.validation.type_enforcement import replace_staged_rows
from sqlbuild.executor.run.constants import NOTHING_WRITTEN, RUN_REPEATED_KEY_CODE
from sqlbuild.executor.run.models import ModelMaterializationContext

_DEDUPE: str = "dedupe"
_EXAMPLE_KEYS: int = 5
_INCOMING: str = "__sqlbuild_incoming"
_EXISTING: str = "__sqlbuild_existing"
_RANK: str = "__sqlbuild_rank"
_ROWS: str = "__sqlbuild_rows"
_OLDER: str = "__sqlbuild_older"
_OLDER_KEYS: str = "__sqlbuild_older_keys"


def settle_repeated_keys(
    *,
    context: ModelMaterializationContext,
    delta_table: str,
    unit: str,
    statement_recorder: StatementRecorder,
) -> tuple[str, ...]:
    """Refuse a batch repeating a key, or keep each key's newest not-older row; warn what's left."""

    entry: ModelPlanEntry = context.entry
    keys: tuple[str, ...] = _settled_key(entry)
    if not keys:
        return ()
    adapter: Any = context.adapter
    delta: str = resolve_qualified_name_parts(
        adapter=adapter,
        database=entry.destination.database,
        schema=entry.destination.schema,
        name=delta_table,
    )
    newest_by: tuple[str, ...] = tuple(entry.newest_by)
    dedupes: bool = (entry.on_duplicate_keys or (_DEDUPE if newest_by else None)) == _DEDUPE
    repeated: tuple[int, int] = _refuse_or_count_repeated(
        context=context, source=delta, keys=keys, unit=unit, dedupes=dedupes
    )
    if not newest_by:
        return ()
    order: str = ", ".join(
        f"CASE WHEN {column} IS NULL THEN 1 ELSE 0 END, {column} DESC"
        for column in (adapter.render_identifier(name) for name in newest_by)
    )
    partition: str = ", ".join(adapter.render_identifier(key) for key in keys)
    if repeated[0]:
        _refuse_ties(context=context, delta=delta, keys=keys, order=order, unit=unit)
    target: str = resolve_relation_location_qualified_name(
        adapter=adapter, location=entry.destination
    )
    newest_rows: str = (
        f"(SELECT * FROM (SELECT *, ROW_NUMBER() OVER (PARTITION BY {partition} ORDER BY {order}) "
        f"AS {_RANK} FROM {delta}) AS __sqlbuild_ranked WHERE __sqlbuild_ranked.{_RANK} = 1)"
    )
    # A join, not a correlated NOT EXISTS: ClickHouse misreads an outer IS NULL inside one.
    older_keys: str = (
        f"(SELECT DISTINCT {_keys(adapter, keys, _INCOMING)}, 1 AS {_OLDER} "
        f"FROM {newest_rows} AS {_INCOMING} INNER JOIN {target} AS {_EXISTING} "
        f"ON {_same_key(adapter, keys, _EXISTING)} WHERE "
        f"{_older(adapter=adapter, newest_by=newest_by, existing=_existing_columns(context))})"
    )
    older: int = _count(context, f"SELECT COUNT(*) FROM {older_keys} AS __sqlbuild_older_keys")
    if not repeated[0] and not older:
        return ()
    staged: int = _count(context, f"SELECT COUNT(*) FROM {delta}")
    columns: str = ", ".join(
        f"{_INCOMING}.{column} AS {column}"
        for column in (
            adapter.render_identifier(info.name)
            for info in inspect_runtime_relation_schema(
                adapter=adapter,
                connection=context.connection,
                database=entry.destination.database,
                schema=entry.destination.schema,
                name=delta_table,
            )
        )
    )
    replace_staged_rows(
        adapter=adapter,
        connection=context.connection,
        staged=(entry.destination.database, entry.destination.schema, delta_table),
        sql=(
            f"SELECT {columns} FROM {newest_rows} AS {_INCOMING} LEFT JOIN {older_keys} AS "
            f"{_OLDER_KEYS} ON {_same_key(adapter, keys, _OLDER_KEYS)} "
            f"WHERE COALESCE({_OLDER_KEYS}.{_OLDER}, 0) = 0"
        ),
        table_config={"table_type": TableType.TRANSIENT, "physical_storage": {}},
        statement_recorder=statement_recorder,
    )
    kept: int = _count(context, f"SELECT COUNT(*) FROM {delta}")
    dropped: int = repeated[1] - repeated[0]
    newest: str = ", ".join(newest_by)
    return (
        *(
            [f"{dropped} rows of repeated {', '.join(keys)} values left out: newest_by {newest}"]
            if dropped
            else []
        ),
        *(
            [f"{staged - dropped - kept} older rows skipped: newest_by {newest}"]
            if staged - dropped - kept
            else []
        ),
    )


def _settled_key(entry: ModelPlanEntry) -> tuple[str, ...]:
    """The key one batch may not repeat: a merge's, or a keyed non-microbatch delete_insert's."""

    if entry.incremental_strategy == IncrementalStrategy.MERGE:
        return tuple(entry.unique_key)
    if (
        entry.incremental_strategy == IncrementalStrategy.DELETE_INSERT
        and not entry.replace_key
        and entry.incremental_mode != IncrementalMode.MICROBATCH
    ):
        return tuple(entry.unique_key)
    return ()


def _refuse_or_count_repeated(
    *,
    context: ModelMaterializationContext,
    source: str,
    keys: tuple[str, ...],
    unit: str,
    dedupes: bool,
) -> tuple[int, int]:
    """Count the repeated keys in `source` and their rows, refusing them unless deduping."""

    adapter: Any = context.adapter
    grouped: str = ", ".join(adapter.render_identifier(key) for key in keys)
    row: Any = adapter.execute(
        connection=context.connection,
        sql=(
            f"SELECT COUNT(*), SUM({_ROWS}) FROM (SELECT COUNT(*) AS {_ROWS} FROM {source} "
            f"GROUP BY {grouped} HAVING COUNT(*) > 1) AS __sqlbuild_repeated"
        ),
    ).fetchone()
    repeated: tuple[int, int] = (int(row[0]), int(row[1] or 0))
    if not repeated[0] or dedupes:
        return repeated
    entry: ModelPlanEntry = context.entry
    raise ExecutorInputError(
        f"model '{entry.name}' produced {repeated[0]} {_key_label(keys)} values more than once "
        f"({_examples(context=context, source=source, keys=keys)}). "
        f"A {entry.incremental_strategy} writes one row per key, and a query's rows have no "
        f"order to choose one by. {NOTHING_WRITTEN.format(unit=unit)}",
        code=RUN_REPEATED_KEY_CODE,
        help=(
            "remove the repeated keys in the model's query, or set newest_by to the columns "
            "whose highest value marks the row to keep"
        ),
    )


def _refuse_ties(
    *,
    context: ModelMaterializationContext,
    delta: str,
    keys: tuple[str, ...],
    order: str,
    unit: str,
) -> None:
    """Refuse a key whose newest rows tie on every newest_by column."""

    adapter: Any = context.adapter
    partition: str = ", ".join(adapter.render_identifier(key) for key in keys)
    top: str = (
        f"(SELECT {partition} FROM (SELECT {partition}, RANK() OVER (PARTITION BY {partition} "
        f"ORDER BY {order}) AS {_RANK} FROM {delta}) AS __sqlbuild_ranked "
        f"WHERE __sqlbuild_ranked.{_RANK} = 1) AS __sqlbuild_top"
    )
    row: Any = adapter.execute(
        connection=context.connection,
        sql=(
            f"SELECT COUNT(*) FROM (SELECT COUNT(*) AS {_ROWS} FROM {top} GROUP BY {partition} "
            "HAVING COUNT(*) > 1) AS __sqlbuild_tied"
        ),
    ).fetchone()
    if not int(row[0]):
        return
    entry: ModelPlanEntry = context.entry
    raise ExecutorInputError(
        f"model '{entry.name}' produced {int(row[0])} {_key_label(keys)} values whose newest "
        f"rows tie on newest_by {', '.join(entry.newest_by)} "
        f"({_examples(context=context, source=top, keys=keys)}), so which row to keep is "
        f"undefined. {NOTHING_WRITTEN.format(unit=unit)}",
        code=RUN_REPEATED_KEY_CODE,
        help="add a column to newest_by that breaks the tie, or remove the repeated rows",
    )


def _examples(*, context: ModelMaterializationContext, source: str, keys: tuple[str, ...]) -> str:
    """Up to five repeated keys of `source`, most repeated first, with their row counts."""

    adapter: Any = context.adapter
    grouped: str = ", ".join(adapter.render_identifier(key) for key in keys)
    cursor: Any = adapter.execute(
        connection=context.connection,
        sql=(
            f"SELECT {grouped}, COUNT(*) FROM {source} GROUP BY {grouped} "
            f"HAVING COUNT(*) > 1 ORDER BY COUNT(*) DESC, {grouped}"
        ),
    )
    found: list[str] = []
    for row in cursor.fetchmany(_EXAMPLE_KEYS):
        values: str = ", ".join(
            f"{key}={'NULL' if value is None else value}"
            for key, value in zip(keys, row[:-1], strict=True)
        )
        found.append(f"{values} in {int(row[-1])} rows")
    return "; ".join(found)


def _key_label(keys: tuple[str, ...]) -> str:
    return f"unique_key ({', '.join(keys)})" if len(keys) > 1 else f"unique_key {keys[0]}"


def _existing_columns(context: ModelMaterializationContext) -> frozenset[str]:
    """The target's column names, compared as the adapter compares them."""

    entry: ModelPlanEntry = context.entry
    columns: tuple[ColumnInfo, ...] = inspect_runtime_relation_schema(
        adapter=context.adapter,
        connection=context.connection,
        database=entry.destination.database,
        schema=entry.destination.schema,
        name=entry.destination.name,
    )
    return frozenset(column_name_key(column.name) for column in columns)


def _older(*, adapter: Any, newest_by: tuple[str, ...], existing: frozenset[str]) -> str:
    """Whether the incoming row is older by `newest_by`: NULL loses, a full tie is not older."""

    # A column the target does not have yet counts as NULL there.

    condition: str = "1 = 0"
    for name in reversed(newest_by):
        column: str = adapter.render_identifier(name)
        incoming: str = f"{_INCOMING}.{column}"
        current: str = f"{_EXISTING}.{column}" if column_name_key(name) in existing else "NULL"
        condition = (
            f"(({incoming} IS NULL AND {current} IS NOT NULL) OR {incoming} < {current} OR "
            f"((({incoming} IS NULL AND {current} IS NULL) OR {incoming} = {current}) "
            f"AND {condition}))"
        )
    return condition


def _keys(adapter: Any, keys: tuple[str, ...], alias: str) -> str:
    return ", ".join(f"{alias}.{adapter.render_identifier(key)}" for key in keys)


def _same_key(adapter: Any, keys: tuple[str, ...], other: str) -> str:
    """Join `other` to the incoming rows on every key column."""

    return " AND ".join(
        f"{other}.{column} = {_INCOMING}.{column}"
        for column in (adapter.render_identifier(key) for key in keys)
    )


def _count(context: ModelMaterializationContext, sql: str) -> int:
    return int(context.adapter.execute(connection=context.connection, sql=sql).fetchone()[0])
