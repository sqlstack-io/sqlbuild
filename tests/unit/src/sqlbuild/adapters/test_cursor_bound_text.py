"""Each warehouse reads a cursor's bounds as text in a string type it accepts, as the planner composes the read."""

from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.classes.strict_adapter import StrictAdapter
from sqlbuild.adapter.contract.types import CursorKind
from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from sqlbuild.adapters.clickhouse.classes.clickhouse_adapter import ClickHouseAdapter
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.adapters.motherduck.classes.motherduck_adapter import MotherDuckAdapter
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from sqlbuild.adapters.sqlite.classes.sqlite_adapter import SqliteAdapter
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from tests.unit.src.sqlbuild.adapters._test_types import AdapterCursorBoundTextTestCase


@pytest.mark.parametrize(
    "test_case",
    (
        AdapterCursorBoundTextTestCase(
            "duckdb casts to VARCHAR",
            DuckDbAdapter(),
            "CAST(MAX(updated_at) AS VARCHAR)",
            "CAST(MAX(updated_at) AS VARCHAR)",
        ),
        AdapterCursorBoundTextTestCase(
            "motherduck casts to VARCHAR",
            MotherDuckAdapter(),
            "CAST(MAX(updated_at) AS VARCHAR)",
            "CAST(MAX(updated_at) AS VARCHAR)",
        ),
        AdapterCursorBoundTextTestCase(
            "postgres casts to VARCHAR, which needs no length",
            PostgresAdapter(),
            "CAST(MAX(updated_at) AS VARCHAR)",
            "CAST(MAX(updated_at) AS VARCHAR)",
        ),
        AdapterCursorBoundTextTestCase(
            "snowflake casts to VARCHAR, which needs no length",
            SnowflakeAdapter(),
            "CAST(MAX(updated_at) AS VARCHAR)",
            "CAST(MAX(updated_at) AS VARCHAR)",
        ),
        AdapterCursorBoundTextTestCase(
            "sqlite casts to VARCHAR, text affinity",
            SqliteAdapter(),
            "CAST(MAX(updated_at) AS VARCHAR)",
            "CAST(MAX(updated_at) AS VARCHAR)",
        ),
        AdapterCursorBoundTextTestCase(
            "sqlserver converts a timestamp to ISO 8601, and an integer fits CAST's 30 characters",
            SqlServerAdapter(),
            "CONVERT(VARCHAR(33), MAX(updated_at), 126)",
            "CAST(MAX(updated_at) AS VARCHAR)",
        ),
        AdapterCursorBoundTextTestCase(
            "databricks casts to STRING, as it refuses VARCHAR without a length",
            DatabricksAdapter(),
            "CAST(MAX(updated_at) AS STRING)",
            "CAST(MAX(updated_at) AS STRING)",
        ),
        AdapterCursorBoundTextTestCase(
            "bigquery casts to STRING, its only text type",
            BigQueryAdapter(),
            "CAST(MAX(updated_at) AS STRING)",
            "CAST(MAX(updated_at) AS STRING)",
        ),
        AdapterCursorBoundTextTestCase(
            "clickhouse casts its OrNull bound to String",
            ClickHouseAdapter(),
            "CAST(maxOrNull(updated_at) AS String)",
            "CAST(maxOrNull(updated_at) AS String)",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_cursor_bound_when_reading_it_as_text_then_casts_to_a_string_type_the_warehouse_accepts(
    test_case: AdapterCursorBoundTextTestCase,
) -> None:
    adapter: StrictAdapter = test_case.adapter
    bound: str = adapter.render_cursor_bound(function="MAX", operand="updated_at")

    assert adapter.render_cursor_text(expression=bound, cursor_type=CursorKind.TIMESTAMP) == (
        test_case.expected_timestamp_sql
    )
    assert adapter.render_cursor_text(expression=bound, cursor_type=CursorKind.INTEGER) == (
        test_case.expected_integer_sql
    )
