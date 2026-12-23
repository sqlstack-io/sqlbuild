"""Real-warehouse e2e: a keyed write whose output keeps lower-case quoted names merges them."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.snowflake._test_types import (
    SnowflakeQuotedMergeE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.snowflake.helpers import (
    build_snowflake_project_toml,
    cleanup_snowflake_schema,
    execute_snowflake_sql,
    fetch_snowflake_rows,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import build_unique_schema_name

_MERGE: str = (
    "MODEL (description 'Orders by region.', materialized incremental,\n"
    "  incremental_strategy merge, unique_key [order_id]{extra});\n\n"
    'SELECT o.order_id, o.region AS "country code", o.total AS "orderTotal", o.updated_at\n'
    "FROM {source} AS o\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeQuotedMergeE2ETestCase(
            description="a merge updates and inserts rows with lower-case quoted columns",
            model=_MERGE.format(extra="", source="{source}"),
            expected_rows=((1, "SE", 15, 2), (2, "NO", 20, 1)),
        ),
        SnowflakeQuotedMergeE2ETestCase(
            description="a merge keeping each key's newest row writes the same columns",
            model=_MERGE.format(extra=", newest_by [updated_at]", source="{source}"),
            expected_rows=((1, "SE", 15, 2), (2, "NO", 20, 1)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_lower_case_quoted_columns_when_merging_on_snowflake_then_rows_update_and_insert(
    tmp_path: Path, test_case: SnowflakeQuotedMergeE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_quoted_merge")
    raw_orders: str = relation_name(schema_name=schema_name, name="RAW_ORDERS")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_quoted_merge",
        repo_files={
            "sqlbuild_project.toml": build_snowflake_project_toml(
                project_name="snowflake_quoted_merge", schema_name=schema_name
            ),
            "sql/models/orders_by_region.sql": test_case.model.format(source=raw_orders),
        },
    )
    try:
        execute_snowflake_sql(schema_name=schema_name, sql=f"CREATE SCHEMA {schema_name}")
        execute_snowflake_sql(
            schema_name=schema_name,
            sql=(
                f"CREATE TABLE {raw_orders} AS SELECT 1 AS order_id, 'SE' AS region, "
                "10 AS total, 1 AS updated_at"
            ),
        )
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        execute_snowflake_sql(
            schema_name=schema_name,
            sql=(f"INSERT OVERWRITE INTO {raw_orders} VALUES (1, 'SE', 15, 2), (2, 'NO', 20, 1)"),
        )

        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert (first.returncode, second.returncode) == (0, 0), (
            first.stdout + first.stderr + second.stdout + second.stderr
        )
        assert (
            fetch_snowflake_rows(
                schema_name=schema_name,
                sql=(
                    'SELECT order_id, "country code", "orderTotal", updated_at FROM '
                    f"{relation_name(schema_name=schema_name, name='ORDERS_BY_REGION')} "
                    "ORDER BY order_id"
                ),
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_snowflake_schema(schema_name=schema_name)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
