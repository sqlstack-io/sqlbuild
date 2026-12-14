"""Local scenario SQL: SQLBabel's DuckDB conversion of project-dialect SQL, and relation names."""

from __future__ import annotations

import re
from collections.abc import Mapping
from typing import Any

from sqlbuild._native import ScenarioArtifactKind
from sqlbuild.executor.local.constants import (
    CONVERTED_DIALECT,
    DIALECT_REASON_CATEGORY,
    LOCAL_DIALECT,
)
from sqlbuild.executor.local.main._convert_local_sql import (
    convert_local_sql,
    file_placed_refusal,
)
from sqlbuild.executor.local.models import ConvertedSql
from sqlbuild.executor.scenario.exceptions import LocalSqlRefusedError
from sqlbuild.executor.scenario.models import LocalSql

_DECIMAL_TYPE: re.Pattern[str] = re.compile(r"DECIMAL\((\d+),\s*(\d+)\)")
_INTEGER_TYPES: frozenset[str] = frozenset(
    {
        "TINYINT",
        "SMALLINT",
        "INTEGER",
        "BIGINT",
        "HUGEINT",
        "UTINYINT",
        "USMALLINT",
        "UINTEGER",
        "UBIGINT",
        "UHUGEINT",
    }
)
_SNOWFLAKE_TYPES: dict[str, str] = {
    "VARCHAR": "VARCHAR",
    "BOOLEAN": "BOOLEAN",
    "DATE": "DATE",
    "TIME": "TIME",
    "TIME_NS": "TIME",
    "TIMESTAMP": "TIMESTAMP_NTZ",
    "TIMESTAMP_NS": "TIMESTAMP_NTZ",
    "TIMESTAMP_MS": "TIMESTAMP_NTZ",
    "TIMESTAMP_S": "TIMESTAMP_NTZ",
    "TIMESTAMP WITH TIME ZONE": "TIMESTAMP_TZ",
    "FLOAT": "FLOAT",
    "DOUBLE": "FLOAT",
    "JSON": "VARIANT",
    "BLOB": "BINARY",
}


def local_table_name(*, kind: ScenarioArtifactKind, logical_name: str) -> str:
    """The DuckDB table a local run creates for one fixture or builds for one model."""

    return f"__sqb_local__{kind.value}__{logical_name}"


def snowflake_type(local_type: str) -> str | None:
    """The Snowflake type SQLBabel converts to DuckDB's `local_type`, or None when there is none."""

    decimal: re.Match[str] | None = _DECIMAL_TYPE.fullmatch(local_type)
    if decimal is not None:
        return f"NUMBER({decimal.group(1)},{decimal.group(2)})"
    if local_type in _INTEGER_TYPES:
        return "NUMBER(38,0)"
    return _SNOWFLAKE_TYPES.get(local_type)


def convert_sql_for_local_duckdb(
    *,
    sql: str,
    source_dialect: str | None,
    schema: Mapping[str, Any] | None,
    time_zone: str | None,
    resource: tuple[str, str, str],
    file: tuple[str, str] | None = None,
) -> LocalSql:
    """DuckDB SQL for `sql`, refusals placed in `file` (path, text): converted or as authored."""

    scenario_name, resource_kind, resource_name = resource
    if source_dialect == LOCAL_DIALECT:
        return LocalSql(sql=sql)
    if source_dialect != CONVERTED_DIALECT:
        raise LocalSqlRefusedError(
            f"Scenario '{scenario_name}' cannot run locally: SQLBabel converts Snowflake SQL "
            f"only, not {source_dialect}",
            refusals=(
                {
                    "category": DIALECT_REASON_CATEGORY,
                    "construct": str(source_dialect),
                    "reason": f"SQLBabel converts Snowflake SQL only, not {source_dialect}",
                },
            ),
        )
    conversion: ConvertedSql = convert_local_sql(
        sql=sql,
        schema=schema,
        time_zone=time_zone,
        path=f"{resource_kind} {resource_name}",
    )
    if not conversion.converted:
        raise LocalSqlRefusedError(
            f"SQLBabel refused the SQL of scenario '{scenario_name}', {resource_kind} "
            f"'{resource_name}':\n{conversion.rendered.rstrip()}",
            refusals=tuple(
                file_placed_refusal(refusal=refusal, sql=sql, file=file)
                for refusal in conversion.refusals
            ),
        )
    return LocalSql(
        sql=conversion.sql, macros=conversion.macros, python_functions=conversion.python_functions
    )


def replace_local_relations(*, sql: str, relation_replacements: dict[str, str]) -> str:
    """Replace planned scenario relation names with local DuckDB relation names."""

    result: str = sql
    original: str
    for original in sorted(
        relation_replacements.keys(), key=lambda value: len(value), reverse=True
    ):
        result = result.replace(original, relation_replacements[original])
    return result
