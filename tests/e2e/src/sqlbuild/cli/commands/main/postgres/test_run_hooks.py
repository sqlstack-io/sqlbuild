"""Run hooks on PostgreSQL."""

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build.run_hooks.helpers import check_run_hooks
from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import PostgresRunHookTestCase
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_postgres_project_toml,
    build_unique_schema_name,
    cleanup_postgres_schema,
    execute_postgres_sql,
    fetch_postgres_rows,
)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRunHookTestCase(
            description="one invalid order",
            expected_rows=[(1, False), (1, False), (2, False), (2, True), (3, False), (3, True)],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_project_hooks_when_building_then_hooks_follow_the_run(
    test_case: PostgresRunHookTestCase, tmp_path: Path, postgres_e2e_config: dict[str, object]
) -> None:
    schema: str = build_unique_schema_name(prefix="orders")
    execute_postgres_sql(sql=f"CREATE SCHEMA {schema}", config=postgres_e2e_config)
    try:
        assert (
            check_run_hooks(
                tmp_path=tmp_path,
                config=build_postgres_project_toml(
                    project_name="orders", schema_name=schema, config=postgres_e2e_config
                ),
                schema=schema,
                query=lambda sql: fetch_postgres_rows(sql=sql, config=postgres_e2e_config),
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_postgres_schema(schema_name=schema, config=postgres_e2e_config)
