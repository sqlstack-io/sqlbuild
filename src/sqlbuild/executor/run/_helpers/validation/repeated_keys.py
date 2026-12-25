"""Rows repeating a `unique_key` in a keyed write: refused, or reduced to the newest."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import (
    IncrementalMode,
    IncrementalStrategy,
    MaterializationType,
    ModelPlanEntry,
    PlanReason,
    fit_auxiliary_relation_name,
)
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.constants import KEY_MATCH
from sqlbuild.adapter.contract.models import ReplacementKey
from sqlbuild.adapter.relations.main.resolve_qualified_name_parts import (
    resolve_qualified_name_parts,
)
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run._helpers.execution.schema import inspect_runtime_relation_schema
from sqlbuild.executor.run._helpers.execution.staging import create_intermediate_table
from sqlbuild.executor.run._helpers.execution.table_config import model_output_config
from sqlbuild.executor.run.constants import NOTHING_WRITTEN, RUN_REPEATED_KEY_CODE
from sqlbuild.executor.run.models import ModelMaterializationContext

_KEYED_STRATEGIES: frozenset[IncrementalStrategy] = frozenset(
    {IncrementalStrategy.MERGE, IncrementalStrategy.DELETE_INSERT}
)
_EXAMPLE_LIMIT: int = 5
_NEWEST_SUFFIX: str = "__newest"
_RANK: str = "__sqlbuild_rank"
_ROWS: str = "__sqlbuild_rows"
_WINNERS: str = "__sqlbuild_winners"
_PRESENT: str = "__sqlbuild_present"
_ORDER: str = "__sqlbuild_order"


def keyed_write(entry: ModelPlanEntry) -> bool:
    """Whether `entry` writes one row per `unique_key`: a non-microbatch keyed merge or delete."""

    return (
        entry.materialization_type is MaterializationType.INCREMENTAL
        and entry.incremental_strategy in _KEYED_STRATEGIES
        and bool(entry.unique_key)
        and not entry.replace_key
        and entry.incremental_mode != IncrementalMode.MICROBATCH
    )


def refuse_repeated_keys(
    *, context: ModelMaterializationContext, relation: str, unit: str
) -> int | None:
    """Refuse `relation`'s repeated keys or `newest_by` ties; count rows past each key's first."""

    entry: ModelPlanEntry = context.entry
    if not keyed_write(entry):
        return None
    adapter: Any = context.adapter
    keys: str = _keys(adapter=adapter, entry=entry, alias=None)
    ranked: str = _ranked(adapter=adapter, entry=entry, relation=relation, columns=keys)
    row: Any = adapter.execute(
        connection=context.connection,
        sql=(
            f"SELECT COUNT(CASE WHEN {_WINNERS} > 1 THEN 1 END), "
            f"SUM(CASE WHEN {_ROWS} > 1 THEN {_ROWS} - 1 ELSE 0 END) FROM (SELECT {keys}, "
            f"COUNT(CASE WHEN {_RANK} = 1 THEN 1 END) AS {_WINNERS}, COUNT(*) AS {_ROWS} "
            f"FROM {ranked} GROUP BY {keys}) AS __sqlbuild_keys"
        ),
    ).fetchall()[0]
    if int(row[0]) == 0:
        return int(row[1] or 0)
    examples: list[str] = [
        _example(entry=entry, row=tuple(found))
        for found in adapter.execute(
            connection=context.connection,
            sql=(
                f"SELECT {keys}, {_ROWS} FROM (SELECT {keys}, COUNT(*) AS {_ROWS}, "
                f"ROW_NUMBER() OVER (ORDER BY COUNT(*) DESC) AS {_ORDER} FROM {ranked} "
                f"WHERE {_RANK} = 1 GROUP BY {keys} HAVING COUNT(*) > 1) AS __sqlbuild_repeated "
                f"WHERE {_ORDER} <= {_EXAMPLE_LIMIT} ORDER BY {_ORDER}"
            ),
        ).fetchall()
    ]
    raise _repeated_key_error(
        entry=entry,
        examples=examples,
        repeated=int(row[0]),
        nothing_written=NOTHING_WRITTEN.format(unit=unit),
    )


def first_build_repeated_keys(
    *,
    context: ModelMaterializationContext,
    built: tuple[str, str],
    statement_recorder: StatementRecorder,
) -> str | None:
    """Refuse a first build's repeated keys, or keep each key's newest row; the skipped note."""

    entry: ModelPlanEntry = context.entry
    if (entry.reason == PlanReason.FULL_REFRESH and not entry.newest_by) or not keyed_write(entry):
        return None
    adapter: Any = context.adapter
    qualified, built_name = built
    extra: int | None = refuse_repeated_keys(context=context, relation=qualified, unit="build")
    if not extra:
        return None
    names: tuple[str, ...] = tuple(
        column.name
        for column in inspect_runtime_relation_schema(
            adapter=adapter,
            connection=context.connection,
            database=entry.destination.database,
            schema=entry.destination.schema,
            name=built_name,
        )
    )
    columns: str = ", ".join(adapter.render_identifier(name) for name in names)
    keys: str = _keys(adapter=adapter, entry=entry, alias=None)
    winners: str = _qualified(
        context=context,
        name=fit_auxiliary_relation_name(
            base_name=entry.destination.name,
            suffix=_NEWEST_SUFFIX,
            identifier_limit=adapter.maximum_identifier_length(),
        ),
    )
    create_intermediate_table(
        adapter=adapter,
        connection=context.connection,
        destination=winners,
        sql=(
            f"SELECT {columns} FROM (SELECT {columns}, ROW_NUMBER() OVER (PARTITION BY {keys} "
            f"ORDER BY {_newest_first(adapter=adapter, entry=entry, alias=None)}) AS {_RANK}, "
            f"COUNT(*) OVER (PARTITION BY {keys}) AS {_ROWS} FROM {qualified}) "
            f"AS __sqlbuild_ranked WHERE {_RANK} = 1 AND {_ROWS} > 1"
        ),
        config=model_output_config(entry),
        statement_recorder=statement_recorder,
    )
    try:
        adapter.delete_insert(
            connection=context.connection,
            destination=qualified,
            sql=f"SELECT {columns} FROM {winners}",
            key=ReplacementKey(columns=entry.unique_key),
            columns=names,
            statement_recorder=statement_recorder,
        )
    finally:
        adapter.drop_table(
            connection=context.connection,
            destination=winners,
            statement_recorder=statement_recorder,
        )
    return _skipped_note(entry=entry, skipped=extra)


def newest_rows(
    *,
    context: ModelMaterializationContext,
    relations: tuple[str, str],
    columns: tuple[str, ...],
    replaced: str | None,
) -> tuple[str, str | None]:
    """SQL picking each key's newest delta row over the target's rows not `replaced`; skip note."""

    adapter: Any = context.adapter
    entry: ModelPlanEntry = context.entry
    delta_qualified, _ = relations
    keys: str = _keys(adapter=adapter, entry=entry, alias=None)
    rendered: tuple[str, ...] = tuple(adapter.render_identifier(column) for column in columns)
    projection: str = ", ".join(rendered)
    incoming: str = (
        f"(SELECT {projection}, ROW_NUMBER() OVER (PARTITION BY {keys} ORDER BY "
        f"{_newest_first(adapter=adapter, entry=entry, alias=None)}) AS {_RANK} "
        f"FROM {delta_qualified}) AS __sqlbuild_incoming"
    )
    arms: tuple[tuple[str, bool], ...] = (("__sqlbuild_existing", False),) + (
        (("__sqlbuild_existing_null", True),)
        if entry.incremental_strategy == IncrementalStrategy.DELETE_INSERT
        else ()
    )
    joins: str = "".join(
        " LEFT JOIN "
        + _existing(adapter=adapter, entry=entry, relations=relations, replaced=replaced, arm=arm)
        for arm in arms
    )
    kept: str = "".join(
        f" AND NOT (COALESCE({name}.{_PRESENT}, 0) = 1 AND ("
        + _older(
            adapter=adapter, columns=entry.newest_by, incoming="__sqlbuild_incoming", existing=name
        )
        + "))"
        for name, _ in arms
    )
    selected: str = ", ".join(f"__sqlbuild_incoming.{column}" for column in rendered)
    sql: str = (
        f"SELECT {selected} FROM {incoming}{joins} WHERE __sqlbuild_incoming.{_RANK} = 1{kept}"
    )
    row: Any = adapter.execute(
        connection=context.connection,
        sql=(
            f"SELECT (SELECT COUNT(*) FROM {delta_qualified}), "
            f"(SELECT COUNT(*) FROM ({sql}) AS __sqlbuild_newest)"
        ),
    ).fetchone()
    return sql, _skipped_note(entry=entry, skipped=int(row[0]) - int(row[1]))


def _skipped_note(*, entry: ModelPlanEntry, skipped: int) -> str | None:
    """`N older rows skipped: newest_by c`, or None when no row was skipped."""

    if skipped <= 0:
        return None
    label: str = "row" if skipped == 1 else "rows"
    return f"{skipped} older {label} skipped: newest_by {', '.join(entry.newest_by)}"


def _qualified(*, context: ModelMaterializationContext, name: str) -> str:
    return resolve_qualified_name_parts(
        adapter=context.adapter,
        database=context.entry.destination.database,
        schema=context.entry.destination.schema,
        name=name,
    )


def _keys(*, adapter: Any, entry: ModelPlanEntry, alias: str | None) -> str:
    prefix: str = "" if alias is None else f"{alias}."
    return ", ".join(f"{prefix}{adapter.render_identifier(key)}" for key in entry.unique_key)


def _key_match(*, adapter: Any, entry: ModelPlanEntry, left: str, right: str, nulls: bool) -> str:
    """`left` and `right` hold one key: by `=`, or with `nulls` also a NULL matching a NULL."""

    pattern: str = adapter.null_safe_join_key_match if nulls else KEY_MATCH
    rendered: tuple[str, ...] = tuple(adapter.render_identifier(key) for key in entry.unique_key)
    return " AND ".join(
        pattern.format(target=f"{left}.{key}", source=f"{right}.{key}") for key in rendered
    )


def _existing(
    *,
    adapter: Any,
    entry: ModelPlanEntry,
    relations: tuple[str, str],
    replaced: str | None,
    arm: tuple[str, bool],
) -> str:
    """The target's newest row per delta key outside `replaced`; `arm` names it and picks NULLs."""

    delta_qualified, target_qualified = relations
    name, nulls = arm
    keys: str = _keys(adapter=adapter, entry=entry, alias=None)
    target_keys: str = _keys(adapter=adapter, entry=entry, alias="__sqlbuild_target")
    newest: str = ", ".join(adapter.render_identifier(column) for column in entry.newest_by)
    filters: list[str] = [] if replaced is None else [f"NOT ({replaced})"]
    key_filter: str = ""
    if nulls:
        filters.append(_has_null_key(adapter=adapter, entry=entry, alias="__sqlbuild_target"))
        key_filter = f" WHERE {_has_null_key(adapter=adapter, entry=entry, alias=None)}"
    where: str = "" if not filters else " WHERE " + " AND ".join(filters)
    return (
        f"(SELECT {keys}, {newest}, {_PRESENT} FROM (SELECT {target_keys}, "
        + ", ".join(
            f"__sqlbuild_target.{adapter.render_identifier(column)}" for column in entry.newest_by
        )
        + f", 1 AS {_PRESENT}, ROW_NUMBER() OVER (PARTITION BY {target_keys} ORDER BY "
        f"{_newest_first(adapter=adapter, entry=entry, alias='__sqlbuild_target')}) AS {_RANK} "
        f"FROM {target_qualified} AS __sqlbuild_target INNER JOIN (SELECT DISTINCT {keys} "
        f"FROM {delta_qualified}{key_filter}) AS __sqlbuild_keys ON "
        + _key_match(
            adapter=adapter,
            entry=entry,
            left="__sqlbuild_target",
            right="__sqlbuild_keys",
            nulls=nulls,
        )
        + f"{where}) AS __sqlbuild_ranked_target WHERE {_RANK} = 1) AS {name} ON "
        + _key_match(
            adapter=adapter, entry=entry, left="__sqlbuild_incoming", right=name, nulls=nulls
        )
    )


def _has_null_key(*, adapter: Any, entry: ModelPlanEntry, alias: str | None) -> str:
    prefix: str = "" if alias is None else f"{alias}."
    return (
        "("
        + " OR ".join(
            f"{prefix}{adapter.render_identifier(key)} IS NULL" for key in entry.unique_key
        )
        + ")"
    )


def _ranked(*, adapter: Any, entry: ModelPlanEntry, relation: str, columns: str) -> str:
    """`relation`'s key columns with `__sqlbuild_rank`: 1 for each row, or its `newest_by` rank."""

    rank: str = (
        f"RANK() OVER (PARTITION BY {columns} ORDER BY "
        f"{_newest_first(adapter=adapter, entry=entry, alias=None)})"
        if entry.newest_by
        else "1"
    )
    return f"(SELECT {columns}, {rank} AS {_RANK} FROM {relation}) AS __sqlbuild_ranked"


def _newest_first(*, adapter: Any, entry: ModelPlanEntry, alias: str | None) -> str:
    """An ORDER BY putting the highest `newest_by` values first and NULLs last."""

    prefix: str = "" if alias is None else f"{alias}."
    columns: tuple[str, ...] = tuple(
        f"{prefix}{adapter.render_identifier(name)}" for name in entry.newest_by
    )
    return ", ".join(
        f"CASE WHEN {column} IS NULL THEN 1 ELSE 0 END, {column} DESC" for column in columns
    )


def _older(*, adapter: Any, columns: tuple[str, ...], incoming: str, existing: str) -> str:
    """Whether the incoming row is older than the existing one; a NULL is older than a value."""

    if not columns:
        return "1 = 0"
    column: str = adapter.render_identifier(columns[0])
    new: str = f"{incoming}.{column}"
    old: str = f"{existing}.{column}"
    rest: str = _older(adapter=adapter, columns=columns[1:], incoming=incoming, existing=existing)
    return (
        f"({new} IS NULL AND {old} IS NOT NULL) OR ({new} IS NOT NULL AND {old} IS NOT NULL "
        f"AND ({new} < {old} OR ({new} = {old} AND ({rest})))) OR ({new} IS NULL AND {old} IS NULL "
        f"AND ({rest}))"
    )


def _example(*, entry: ModelPlanEntry, row: tuple[Any, ...]) -> str:
    values: str = ", ".join(
        f"{key}={_value_text(value)}" for key, value in zip(entry.unique_key, row, strict=False)
    )
    return f"{values} ({int(row[-1])} rows)"


def _value_text(value: Any) -> str:
    if value is None:
        return "NULL"
    if isinstance(value, str):
        return repr(value)
    return str(value)


def _repeated_key_error(
    *, entry: ModelPlanEntry, examples: list[str], repeated: int, nothing_written: str
) -> ExecutorInputError:
    keys: str = ", ".join(entry.unique_key)
    label: str = "key" if repeated == 1 else "keys"
    listed: str = "; ".join(examples)
    if entry.newest_by:
        newest: str = ", ".join(entry.newest_by)
        return ExecutorInputError(
            f"model '{entry.name}' produced rows that repeat a unique_key ({keys}) and tie on "
            f"newest_by ({newest}), so no row of that key is the newest: {listed}"
            f"{'' if repeated <= len(examples) else f'; {repeated} {label} in all'}. "
            f"{nothing_written}",
            code=RUN_REPEATED_KEY_CODE,
            help=(
                "add a newest_by column that tells the tied rows apart, or remove the repeated "
                "rows from the model's output"
            ),
        )
    return ExecutorInputError(
        f"model '{entry.name}' produced rows that repeat a unique_key ({keys}): {listed}"
        f"{'' if repeated <= len(examples) else f'; {repeated} {label} in all'}. A keyed write "
        f"keeps one row per key, and warehouses differ on which one. {nothing_written}",
        code=RUN_REPEATED_KEY_CODE,
        help=(
            "remove the repeated rows from the model's output, or set newest_by to keep each "
            "key's row with the highest value of a column such as updated_at"
        ),
    )
