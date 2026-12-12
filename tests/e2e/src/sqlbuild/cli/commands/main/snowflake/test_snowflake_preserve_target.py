"""Snowflake e2e coverage: a `preserve` target keeps SQLBuild's own tables in its default schema."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.snowflake._test_types import (
    SnowflakePreservedOwnTablesE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.snowflake.helpers import (
    build_snowflake_project_toml,
    cleanup_snowflake_schema,
    fetch_snowflake_rows,
    fetch_snowflake_schema_names,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import (
    build_snowflake_connection_config,
    build_unique_schema_name,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakePreservedOwnTablesE2ETestCase(
            description="own tables and diff scratch tables go to the default schema",
            right_query_template=(
                "SELECT order_id, amount_cents FROM {model_schema}.orders WHERE order_id = 1"
            ),
            expected_diff_exit_code=1,
            expected_cleanup_fragment="Query diff immediate cleanup  OK  (2 removed",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_preserve_target_when_building_and_diffing_on_snowflake_then_no_preserve_schema(
    tmp_path: Path, test_case: SnowflakePreservedOwnTablesE2ETestCase
) -> None:
    model_schema: str = build_unique_schema_name(prefix="sqlbuild_preserve_models")
    state_schema: str = build_unique_schema_name(prefix="sqlbuild_preserve_state")
    database: str = str(build_snowflake_connection_config(schema=state_schema)["database"])
    connection_toml, targets_header, _ = build_snowflake_project_toml(
        project_name="snowflake_preserve", schema_name="preserve"
    ).partition("[targets.dev]\n")
    assert targets_header, "the Snowflake project helper no longer writes [targets.dev]"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_preserve",
        repo_files={
            "sqlbuild_project.toml": (
                f"{connection_toml}[targets.dev]\n"
                f'database = "{database}"\nschema = "preserve"\n'
                f'default_schema = "{state_schema}"\n\n'
                f'[defaults]\nmaterialized = "table"\nschema = "{model_schema}"\n\n'
                "[rules]\nselect = []\n"
            ),
            "sql/models/orders.sql": (
                'MODEL (description "Orders.");\n\n'
                "SELECT 1 AS order_id, 100 AS amount_cents\n"
                "UNION ALL\nSELECT 2 AS order_id, 200 AS amount_cents\n"
            ),
        },
    )
    assert fetch_snowflake_schema_names(schema_name=state_schema, name="PRESERVE") == (), (
        "a PRESERVE schema already exists in the test database; drop it before running this test"
    )

    try:
        build: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        diff: subprocess.CompletedProcess[str] = run_sqb(
            command=(
                "--no-color",
                "diff",
                "--left-query",
                f"SELECT order_id, amount_cents FROM {model_schema}.orders",
                "--right-query",
                test_case.right_query_template.format(model_schema=model_schema),
                "--key",
                "order_id",
            ),
            project_dir=project_dir,
        )
        preserve_schemas: tuple[str, ...] = fetch_snowflake_schema_names(
            schema_name=state_schema, name="PRESERVE"
        )
        cost_schemas: tuple[tuple[object, ...], ...] = fetch_snowflake_rows(
            schema_name=state_schema,
            sql=(
                f"SELECT table_schema FROM {database}.information_schema.tables "
                "WHERE UPPER(table_name) = '_SQLBUILD_RESOURCE_COSTS' "
                f"AND table_schema IN ('{state_schema}', '{model_schema}', 'PRESERVE')"
            ),
        )

        assert build.returncode == 0, build.stdout + build.stderr
        assert diff.returncode == test_case.expected_diff_exit_code, diff.stdout + diff.stderr
        assert f"Query diff materialization  OK  ({state_schema};" in diff.stderr, diff.stderr
        assert test_case.expected_cleanup_fragment in diff.stderr, diff.stderr
        assert preserve_schemas == ()
        assert cost_schemas == ((state_schema,),)
    finally:
        cleanup_snowflake_schema(schema_name=model_schema)
        cleanup_snowflake_schema(schema_name=state_schema)
        cleanup_snowflake_schema(schema_name="PRESERVE")
