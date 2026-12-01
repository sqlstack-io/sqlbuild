"""Without a target database, SQLBuild's own tables carry no database part on any adapter."""

from __future__ import annotations

import pytest

from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from sqlbuild.adapters.clickhouse.classes.clickhouse_adapter import ClickHouseAdapter
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.adapters.motherduck.classes.motherduck_adapter import MotherDuckAdapter
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from tests.unit.src.sqlbuild.adapters._test_types import OwnTableLocationTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        OwnTableLocationTestCase(
            description="BigQuery: the connection's project",
            adapter=BigQueryAdapter(),
            expected_relation="`sqlbuild_state._sqlbuild_resource_costs`",
        ),
        OwnTableLocationTestCase(
            description="ClickHouse: no database level",
            adapter=ClickHouseAdapter(),
            expected_relation="sqlbuild_state._sqlbuild_resource_costs",
        ),
        OwnTableLocationTestCase(
            description="Databricks: the connection's catalog",
            adapter=DatabricksAdapter(),
            expected_relation="`sqlbuild_state`.`_sqlbuild_resource_costs`",
        ),
        OwnTableLocationTestCase(
            description="DuckDB: the connection's database file",
            adapter=DuckDbAdapter(),
            expected_relation="sqlbuild_state._sqlbuild_resource_costs",
        ),
        OwnTableLocationTestCase(
            description="MotherDuck: the connection's database, else the account default",
            adapter=MotherDuckAdapter(),
            expected_relation="sqlbuild_state._sqlbuild_resource_costs",
        ),
        OwnTableLocationTestCase(
            description="Postgres: the connection's database",
            adapter=PostgresAdapter(),
            expected_relation="sqlbuild_state._sqlbuild_resource_costs",
        ),
        OwnTableLocationTestCase(
            description="Snowflake: the connection's database, else the user's default namespace",
            adapter=SnowflakeAdapter(),
            expected_relation="sqlbuild_state._sqlbuild_resource_costs",
        ),
        OwnTableLocationTestCase(
            description="SQL Server: the connection's database, else master",
            adapter=SqlServerAdapter(),
            expected_relation="sqlbuild_state._sqlbuild_resource_costs",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_no_target_database_when_naming_own_tables_then_the_session_database_holds_them(
    test_case: OwnTableLocationTestCase,
) -> None:
    database: str | None = test_case.adapter.default_database()
    relation: str | None = test_case.adapter.render_qualified_name(
        database=database, schema="sqlbuild_state", name="_sqlbuild_resource_costs"
    )

    assert relation == test_case.expected_relation


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
