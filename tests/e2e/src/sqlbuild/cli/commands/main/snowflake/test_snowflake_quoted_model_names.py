"""Snowflake e2e: models given quoted names build, rebuild and fully refresh."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.snowflake._test_types import (
    SnowflakeQuotedModelNamesE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.snowflake.helpers import (
    build_snowflake_project_toml,
    cleanup_snowflake_schema,
    execute_snowflake_sql,
    fetch_snowflake_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import build_unique_schema_name


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeQuotedModelNamesE2ETestCase(
            description="a table and a delete_insert incremental named with spaces",
            models={
                "large_orders": (
                    "MODEL (description 'Orders over 102 cents.', materialized table,\n"
                    "  alias '\"large orders\"');\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders") '
                    "WHERE amount_cents > 102\n"
                ),
                "replaced_orders": (
                    "MODEL (description 'Orders replaced by id.', materialized incremental,\n"
                    "  incremental_strategy delete_insert, unique_key [order_id],\n"
                    "  alias '\"replaced orders\"');\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders")\n'
                ),
                "order_totals": (
                    "MODEL (description 'Each large order.', materialized table);\n\n"
                    'SELECT l.order_id, r.amount_cents FROM __ref("large_orders") AS l\n'
                    'JOIN __ref("replaced_orders") AS r ON r.order_id = l.order_id\n'
                ),
            },
            expected_rows={
                '"large orders"': ((3, 103), (4, 104), (6, 206)),
                '"replaced orders"': ((1, 101), (2, 102), (3, 103), (4, 104), (6, 206)),
                "order_totals": ((3, 103), (4, 104), (6, 206)),
            },
        ),
        SnowflakeQuotedModelNamesE2ETestCase(
            description="a table and a delete_insert incremental with mixed-case quoted names",
            models={
                "orders": (
                    "MODEL (description 'Orders over 102 cents.', materialized table,\n"
                    "  alias '\"Orders\"');\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders") '
                    "WHERE amount_cents > 102\n"
                ),
                "replaced": (
                    "MODEL (description 'Orders replaced by id.', materialized incremental,\n"
                    "  incremental_strategy delete_insert, unique_key [order_id],\n"
                    "  alias '\"Replaced\"');\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders")\n'
                ),
            },
            expected_rows={
                '"Orders"': ((3, 103), (4, 104), (6, 206)),
                '"Replaced"': ((1, 101), (2, 102), (3, 103), (4, 104), (6, 206)),
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_quoted_model_names_when_rebuilding_on_snowflake_then_rows_match(
    tmp_path: Path, test_case: SnowflakeQuotedModelNamesE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_quoted_names")
    raw_schema_name: str = f"{schema_name}_RAW"
    execute_snowflake_sql(schema_name=raw_schema_name, sql=f"CREATE SCHEMA {raw_schema_name}")
    execute_snowflake_sql(
        schema_name=raw_schema_name,
        sql=(
            f"CREATE TABLE {raw_schema_name}.raw_orders AS SELECT column1 AS order_id, "
            "column2 AS amount_cents FROM VALUES (1, 101), (2, 102), (3, 103), (4, 104)"
        ),
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_quoted_names",
        repo_files={
            "sqlbuild_project.toml": build_snowflake_project_toml(
                project_name="snowflake_quoted_names", schema_name=schema_name
            ),
            "sql/sources/raw.yml": (
                "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
                f"    schema: {raw_schema_name}\n    table: raw_orders\n"
            ),
            **{f"sql/models/{name}.sql": sql for name, sql in test_case.models.items()},
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        execute_snowflake_sql(
            schema_name=raw_schema_name,
            sql=f"INSERT INTO {raw_schema_name}.raw_orders VALUES (6, 206)",
        )

        for command in (("--no-color", "build"), ("--no-color", "build", "--full-refresh")):
            rebuild: subprocess.CompletedProcess[str] = run_sqb(
                command=command, project_dir=project_dir
            )

            assert rebuild.returncode == 0, rebuild.stdout + rebuild.stderr
            for relation, rows in test_case.expected_rows.items():
                assert (
                    fetch_snowflake_rows(
                        schema_name=schema_name,
                        sql=f"SELECT * FROM {schema_name}.{relation} ORDER BY 1",
                    )
                    == rows
                ), (command, relation)
    finally:
        cleanup_snowflake_schema(schema_name=schema_name)
        cleanup_snowflake_schema(schema_name=raw_schema_name)
