"""SQL Server E2E coverage: SQL run hooks read the run's outcome as a T-SQL bit."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    SqlServerRunHookTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    fetch_sqlserver_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_ORDERS: str = "MODEL (description 'Orders.', materialized table);\n\nSELECT 1 AS id\n"


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerRunHookTestCase(
            description="a passing build records 0",
            models={"orders": _ORDERS},
            expected_rows=((0,),),
        ),
        SqlServerRunHookTestCase(
            description="a failing build records 1",
            models={
                "orders": _ORDERS,
                "invalid_order": (
                    "MODEL (description 'Invalid order.', materialized table);\n\n"
                    "SELECT CAST('invalid' AS INT) AS id\n"
                ),
            },
            expected_rows=((1,),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_sql_post_run_hook_when_building_on_sqlserver_then_it_records_the_outcome(
    test_case: SqlServerRunHookTestCase,
    tmp_path: Path,
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema: str = build_unique_schema_name(prefix="run_hooks")
    ensure_sqlserver_schema_ready(schema_name=schema, config=config)
    table: str = f"[{schema}].[hook_log]"
    hooks: str = (
        "\n[hooks]\n"
        f"pre_run = ['inline_sql(\"CREATE TABLE {table} (failed BIT)\")']\n"
        f"post_run = ['inline_sql(\"INSERT INTO {table} VALUES (__run_failed())\")']\n"
    )
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="run_hooks",
        repo_files={
            "sqlbuild_project.toml": build_sqlserver_project_toml(
                project_name="run_hooks", schema_name=schema, config=config
            )
            + hooks,
            **{f"sql/models/{name}.sql": sql for name, sql in test_case.models.items()},
        },
    )
    try:
        result: subprocess.CompletedProcess[str] = run_sqb(command=("build",), project_dir=project)
        rows: tuple[tuple[object, ...], ...] = fetch_sqlserver_rows(
            sql=f"SELECT CAST(failed AS INT) FROM {table}", config=config
        )

        assert rows == test_case.expected_rows, result.stdout + result.stderr
    finally:
        cleanup_sqlserver_schema(schema_name=schema, config=config)
