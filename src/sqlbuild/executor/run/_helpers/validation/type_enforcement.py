"""Type enforcement for staged table materialization."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from sqlbuild._native import TYPE_ENFORCEMENT_RELATION_SUFFIX, fit_auxiliary_relation_name
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapter.contract.types import TypeFamily
from sqlbuild.adapter.relations.main.resolve_qualified_name_parts import (
    resolve_qualified_name_parts,
)
from sqlbuild.adapter.type_system.main.normalize_type import normalize_type
from sqlbuild.adapter.type_system.main.stored_declared_type import stored_declared_type
from sqlbuild.adapter.type_system.main.text_cast_truncates import text_cast_truncates
from sqlbuild.adapter.type_system.main.text_retyped import text_retyped
from sqlbuild.adapter.type_system.main.type_holds import type_holds
from sqlbuild.adapter.type_system.main.types_equal import types_equal
from sqlbuild.executor.run._helpers.execution.schema import inspect_runtime_relation_schema
from sqlbuild.executor.run._helpers.validation.altered_text import refuse_altered_text
from sqlbuild.executor.run.constants import TYPE_ARGUMENTS_OPEN


def enforce_types_staged(
    *,
    adapter: BaseAdapter,
    connection: Any,
    staging_qualified: str,
    staging_database: str | None,
    staging_schema: str | None,
    staging_table: str,
    declared_columns: tuple[ColumnInfo, ...],
    table_config: Mapping[str, object],
    statement_recorder: StatementRecorder,
    adopted_columns: tuple[ColumnInfo, ...] = (),
) -> None:
    """Inspect staging columns and rebuild with casts for declared types."""

    produced_columns: tuple[ColumnInfo, ...] = inspect_runtime_relation_schema(
        adapter=adapter,
        connection=connection,
        database=staging_database,
        schema=staging_schema,
        name=staging_table,
    )
    produced: dict[str, str] = {column_name_key(col.name): col.type for col in produced_columns}
    stored: dict[str, str] = {column_name_key(col.name): col.type for col in adopted_columns}
    declared_map: dict[str, str] = {
        column_name_key(col.name): col.type
        for col in declared_columns
        if not _keeps_produced(
            adapter=adapter,
            declared_type=col.type,
            produced_type=produced.get(column_name_key(col.name)),
            stored_type=stored.get(column_name_key(col.name)),
        )
    }
    if not any(
        name in produced
        and not types_equal(
            left=produced[name], right=declared_type, dialect=adapter.sql_analysis_dialect_name
        )
        for name, declared_type in declared_map.items()
    ):
        return

    refuse_altered_text(
        adapter=adapter,
        connection=connection,
        qualified=staging_qualified,
        columns=tuple(
            (column, declared_map[column_name_key(column.name)])
            for column in produced_columns
            if column_name_key(column.name) in declared_map
            and _cast_may_alter(
                adapter=adapter,
                declared_type=declared_map[column_name_key(column.name)],
                produced_type=column.type,
            )
        ),
    )
    projection_sql: str = _build_type_enforcement_projection(
        adapter=adapter,
        produced_columns=produced_columns,
        declared_map=declared_map,
    )
    enforced_qualified: str = resolve_qualified_name_parts(
        adapter=adapter,
        database=staging_database,
        schema=staging_schema,
        name=type_enforcement_relation_name(adapter=adapter, staging_table=staging_table),
    )
    adapter.create_table_as(
        connection=connection,
        destination=enforced_qualified,
        sql=f"SELECT {projection_sql} FROM {staging_qualified}",
        config={**table_config, "column_types": declared_map},
        statement_recorder=statement_recorder,
    )
    adapter.drop_table(
        connection=connection, destination=staging_qualified, statement_recorder=statement_recorder
    )
    adapter.rename(
        connection=connection,
        origin=enforced_qualified,
        destination=staging_qualified,
        statement_recorder=statement_recorder,
    )


def adopted_stored_columns(
    *,
    adapter: BaseAdapter,
    declared_columns: tuple[ColumnInfo, ...],
    stored_columns: tuple[ColumnInfo, ...],
) -> tuple[ColumnInfo, ...]:
    """The stored columns whose type a length-less text declaration takes on."""

    stored: dict[str, ColumnInfo] = {
        column_name_key(column.name): column for column in stored_columns
    }
    return tuple(
        stored[key]
        for column in declared_columns
        if (key := column_name_key(column.name)) in stored
        and column.type
        != stored_declared_type(
            declared=column.type,
            bare_text_type=adapter.stored_bare_text_type,
            stored=stored[key].type,
        )
    )


def _cast_may_alter(*, adapter: BaseAdapter, declared_type: str, produced_type: str) -> bool:
    """Whether casting a produced value to the declared text type could change it."""

    dialect: str | None = adapter.sql_analysis_dialect_name
    if _prints_as_text(declared_type=declared_type, produced_type=produced_type, dialect=dialect):
        return True
    return text_retyped(
        target_type=declared_type, delta_type=produced_type, dialect=dialect
    ) and not (
        TYPE_ARGUMENTS_OPEN in declared_type
        and type_holds(target_type=declared_type, delta_type=produced_type, dialect=dialect)
    )


def _prints_as_text(*, declared_type: str, produced_type: str, dialect: str | None) -> bool:
    """Whether a known non-text value is cast to a declared text type, which may cut its text."""

    return normalize_type(
        type_sql=declared_type, dialect=dialect
    ).family == TypeFamily.STRING and normalize_type(
        type_sql=produced_type, dialect=dialect
    ).family not in (TypeFamily.STRING, TypeFamily.OTHER)


def _keeps_produced(
    *, adapter: BaseAdapter, declared_type: str, produced_type: str | None, stored_type: str | None
) -> bool:
    """Whether a column skips its cast: it meets a length-less declaration, or INSERT checks it."""

    if produced_type is None:
        return False
    dialect: str | None = adapter.sql_analysis_dialect_name
    adopted: str = stored_declared_type(
        declared=declared_type, bare_text_type=adapter.stored_bare_text_type, stored=produced_type
    )
    if adopted != declared_type and types_equal(left=produced_type, right=adopted, dialect=dialect):
        return True
    return (
        stored_type is not None
        and types_equal(left=stored_type, right=declared_type, dialect=dialect)
        and text_cast_truncates(
            target_type=declared_type, delta_type=produced_type, dialect=dialect
        )
    )


def _build_type_enforcement_projection(
    *,
    adapter: BaseAdapter,
    produced_columns: tuple[ColumnInfo, ...],
    declared_map: dict[str, str],
) -> str:
    """Render adapter-aware projections that preserve names while coercing selected columns."""

    projection_parts: list[str] = []
    produced_column: ColumnInfo
    for produced_column in produced_columns:
        declared_type: str | None = declared_map.get(column_name_key(produced_column.name))
        quoted_column: str = adapter.render_identifier(produced_column.name)
        if declared_type is None:
            projection_parts.append(quoted_column)
        else:
            projection_parts.append(
                adapter.render_source_expression_cast(
                    expression=quoted_column,
                    target_type=declared_type,
                    alias=quoted_column,
                    source_type=produced_column.type,
                )
            )
    return ", ".join(projection_parts)


def type_enforcement_relation_name(*, adapter: BaseAdapter, staging_table: str) -> str:
    """Return the fitted name of the relation type enforcement rebuilds staging into."""

    return fit_auxiliary_relation_name(
        base_name=staging_table,
        suffix=TYPE_ENFORCEMENT_RELATION_SUFFIX,
        identifier_limit=adapter.maximum_identifier_length(),
    )


def stored_declared_columns(
    *,
    adapter: BaseAdapter,
    declared_columns: tuple[ColumnInfo, ...],
    stored_columns: tuple[ColumnInfo, ...] = (),
) -> tuple[ColumnInfo, ...]:
    """Declared columns typed as `adapter` stores them; a stored column of another type keeps it."""

    stored: dict[str, str] = {
        column_name_key(column.name): column.type for column in stored_columns
    }
    return tuple(
        ColumnInfo(
            name=column.name,
            type=stored_declared_type(
                declared=column.type,
                bare_text_type=adapter.stored_bare_text_type,
                stored=stored.get(column_name_key(column.name)),
            ),
        )
        for column in declared_columns
    )
