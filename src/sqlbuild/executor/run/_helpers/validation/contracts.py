"""Runtime validation for enforced model contracts."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import (
    ModelPlanEntry,
    SchemaDynamicColumnFamily,
    matching_dynamic_families,
    same_listed_column_type,
    stored_column_name,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.adapter.contract.main.is_quoted_identifier import is_quoted_identifier
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapter.contract.types import TypeDialect
from sqlbuild.adapter.type_system.main.stored_declared_type import stored_declared_type
from sqlbuild.adapter.type_system.main.types_equal import types_equal
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run.constants import (
    CLOSING_SEMICOLON,
    DECLARED_ORDER_ALIAS,
    RUNTIME_CONTRACT_EXTRA_COLUMN_CODE,
    RUNTIME_CONTRACT_MISSING_COLUMN_CODE,
    RUNTIME_CONTRACT_MISSING_DECLARATIONS_CODE,
    RUNTIME_CONTRACT_TYPE_MISMATCH_CODE,
)


def declared_order_sql(
    *, adapter: BaseAdapter, connection: Any, entry: ModelPlanEntry, sql: str
) -> str:
    """`sql` in its contract's order and spelling; the warehouse names columns compile can't."""

    inferred: tuple[str, ...] | None = entry.expected_output_columns
    if not entry.contract_enforced or entry.contract_dynamic_columns:
        return sql
    declared: dict[str, str] = {
        column_name_key(column.name): _stored_name(adapter=adapter, name=column.name)
        for column in entry.contract_columns
    }
    stored: tuple[str, ...] = _inferred_stored_names(
        adapter=adapter, inferred=inferred or (), declared=declared
    )
    if _keeps_order(names=stored, renames=_declared_renames(names=stored, declared=declared)):
        return sql
    body: str = CLOSING_SEMICOLON.sub("", sql.strip())
    produced: tuple[str, ...] = adapter.query_column_names(connection=connection, sql=f"\n{body}\n")
    renames: tuple[tuple[str, str], ...] | None = _declared_renames(
        names=produced, declared=declared
    )
    if renames is None or _keeps_order(names=produced, renames=renames):
        return sql
    items: list[str] = []
    for source, target in renames:
        item: str = adapter.render_exact_identifier(source)
        items.append(
            item if source == target else f"{item} AS {adapter.render_exact_identifier(target)}"
        )
    projection: str = ", ".join(items)
    return (
        f"SELECT {projection} FROM (\n{body}\n) AS "
        f"{adapter.render_identifier(DECLARED_ORDER_ALIAS)}"
    )


def stored_declared_names(*, adapter: BaseAdapter, entry: ModelPlanEntry) -> dict[str, str]:
    """Each declared column's name key, and the name the warehouse stores that column under."""

    declared: dict[str, str] = {
        column_name_key(column.name): _stored_name(adapter=adapter, name=column.name)
        for column in entry.contract_columns
    }
    if entry.contract_enforced and not entry.contract_dynamic_columns:
        return declared
    inferred_names_resolved: bool = adapter.sql_analysis_dialect_name != TypeDialect.SNOWFLAKE
    inferred: tuple[str, ...] = tuple(
        name if inferred_names_resolved else _stored_name(adapter=adapter, name=name)
        for name in entry.expected_output_columns or ()
    )
    return declared | {
        column_name_key(name): name for name in inferred if column_name_key(name) in declared
    }


def _inferred_stored_names(
    *, adapter: BaseAdapter, inferred: tuple[str, ...], declared: dict[str, str]
) -> tuple[str, ...]:
    """The names the warehouse stores for compile's inferred output names."""

    inferred_names_resolved: bool = adapter.sql_analysis_dialect_name != TypeDialect.SNOWFLAKE
    return tuple(
        name
        if inferred_names_resolved and name in declared.values()
        else _stored_name(adapter=adapter, name=name)
        for name in inferred
    )


def _stored_name(*, adapter: BaseAdapter, name: str) -> str:
    """The column name the adapter's warehouse stores for `name` as a model writes it."""

    quoted: bool = is_quoted_identifier(name)
    written: str = name[1:-1].replace('""', '"') if quoted else name
    return stored_column_name(adapter.sql_analysis_dialect_name, written, quoted)


def _declared_renames(
    *, names: tuple[str, ...], declared: dict[str, str]
) -> tuple[tuple[str, str], ...] | None:
    """`names` with the names they take, declared first; None unless each declared occurs once."""

    by_key: dict[str, str] = {column_name_key(name): name for name in names}
    if len(by_key) != len(names) or not all(key in by_key for key in declared):
        return None
    return tuple((by_key[key], target) for key, target in declared.items()) + tuple(
        (name, name) for name in names if column_name_key(name) not in declared
    )


def require_declared_columns(*, entry: ModelPlanEntry, names: tuple[str, ...]) -> None:
    """Fail with K008, naming the model, unless `names` hold every declared column."""

    present: set[str] = {column_name_key(name) for name in names}
    missing_names: tuple[str, ...] = tuple(
        column.name
        for column in entry.contract_columns
        if column_name_key(column.name) not in present
    )
    if missing_names:
        raise ExecutorInputError(
            f"model '{entry.name}' runtime contract missing columns: {', '.join(missing_names)}",
            code=RUNTIME_CONTRACT_MISSING_COLUMN_CODE,
        )


def _keeps_order(*, names: tuple[str, ...], renames: tuple[tuple[str, str], ...] | None) -> bool:
    """Whether `renames` leave `names` as they are: same order, same spelling."""

    return renames == tuple((name, name) for name in names)


def validate_runtime_contract(
    *,
    entry: ModelPlanEntry,
    actual_columns: tuple[ColumnInfo, ...],
    dialect: TypeDialect | str | None = None,
    declared_dialect: str | None = None,
    check_types: bool = True,
    bare_text_type: str | None = None,
) -> None:
    """Validate actual columns against an enforced contract; types match in either dialect."""

    if not entry.contract_enforced:
        return
    if not entry.contract_columns and not entry.contract_dynamic_columns:
        raise ExecutorInputError(
            f"model '{entry.name}' has contract enforced but declares no columns",
            code=RUNTIME_CONTRACT_MISSING_DECLARATIONS_CODE,
        )

    declared_by_name: dict[str, ColumnInfo] = {
        column_name_key(column.name): column for column in entry.contract_columns
    }

    require_declared_columns(entry=entry, names=tuple(column.name for column in actual_columns))

    extra_columns: tuple[ColumnInfo, ...] = tuple(
        column for column in actual_columns if column_name_key(column.name) not in declared_by_name
    )
    extra_names: tuple[str, ...] = tuple(
        column.name
        for column in extra_columns
        if len(
            matching_dynamic_families(
                families=entry.contract_dynamic_columns,
                column_name=column.name,
            )
        )
        != 1
    )
    if extra_names:
        raise ExecutorInputError(
            f"model '{entry.name}' runtime contract has extra columns: {', '.join(extra_names)}",
            code=RUNTIME_CONTRACT_EXTRA_COLUMN_CODE,
        )
    if not check_types:
        return

    dialects: tuple[TypeDialect | str | None, ...] = (
        (dialect,) if declared_dialect is None else (dialect, declared_dialect)
    )
    mismatches: list[str] = []
    for column in extra_columns:
        matching: tuple[SchemaDynamicColumnFamily, ...] = matching_dynamic_families(
            families=entry.contract_dynamic_columns,
            column_name=column.name,
        )
        if len(matching) != 1:
            continue
        family: SchemaDynamicColumnFamily = matching[0]
        if not _same_type(declared=family.type, listed=column.type, dialects=dialects):
            mismatches.append(
                f"runtime dynamic column '{column.name}' has type "
                f"{column.type} but family '{family.name}' declares {family.type}"
            )

    actual_column: ColumnInfo
    for actual_column in actual_columns:
        declared_column: ColumnInfo | None = declared_by_name.get(
            column_name_key(actual_column.name)
        )
        if declared_column is None:
            continue
        if not declared_column.type or not actual_column.type:
            continue
        if _same_type(
            declared=declared_column.type,
            listed=actual_column.type,
            dialects=dialects,
        ) or declared_column.type != stored_declared_type(
            declared=declared_column.type, bare_text_type=bare_text_type, stored=actual_column.type
        ):
            continue
        mismatches.append(
            f"runtime contract column '{declared_column.name}' "
            f"has type {actual_column.type} but contract declares {declared_column.type}"
        )
    if mismatches:
        raise ExecutorInputError(
            f"model '{entry.name}' {'; '.join(mismatches)}",
            code=RUNTIME_CONTRACT_TYPE_MISMATCH_CODE,
        )


def _same_type(
    *, declared: str, listed: str, dialects: tuple[TypeDialect | str | None, ...]
) -> bool:
    """Whether the listed type is the declared one in any of the dialects, as compiles see them."""

    return any(
        types_equal(left=listed, right=declared, dialect=dialect)
        or same_listed_column_type(None if dialect is None else str(dialect), declared, listed)
        for dialect in dialects
    )
