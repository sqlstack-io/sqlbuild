"""SQL Server E2E coverage: view and function models build in a target that names its database."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    SqlServerTargetDatabaseE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    execute_sqlserver_sql,
    fetch_sqlserver_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_FUNCTION: str = (
    "FUNCTION (description 'Half of an amount.', arguments (amount INT), returns INT);\n\n"
    "amount / {divisor}\n"
)
_VIEW: str = (
    "MODEL (description 'Staged orders.', materialized view);\n\n"
    'SELECT order_id, amount{extra} FROM __source("raw_orders")\n'
)
_TABLE: str = (
    "MODEL (description 'Orders with half amounts.', materialized table{migration});\n\n"
    'SELECT order_id, __udf("half_amount")(amount) AS {columns} FROM __ref("stg_orders")\n'
)
_RENAMED: str = ", migrate_from fct_orders, columns (half (migrate_from half_amount))"


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerTargetDatabaseE2ETestCase(
            description=(
                "views and functions build, are replaced, and the old-name view of a renamed "
                "table and column is altered when the table gains a column"
            ),
            builds=(
                (2, "", "fct_orders", "", "half_amount"),
                (5, ", amount AS amount_again", "fct_orders", "", "half_amount"),
                (5, ", amount AS amount_again", "fact_orders", _RENAMED, "half"),
                (
                    5,
                    ", amount AS amount_again",
                    "fact_orders",
                    _RENAMED,
                    "half, order_id AS order_key",
                ),
            ),
            expected_old_name_rows=((1, 2), (2, 6)),
            expected_views=(("fct_orders",), ("stg_orders",)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_target_naming_a_database_when_building_views_and_functions_then_they_build(
    test_case: SqlServerTargetDatabaseE2ETestCase, tmp_path: Path
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    database: str = build_unique_schema_name(prefix="sqb_target_db")
    schema: str = "analytics"
    execute_sqlserver_sql(sql=f"CREATE DATABASE [{database}]", config=config)
    try:
        execute_sqlserver_sql(
            sql=f"EXEC [{database}].sys.sp_executesql N'CREATE SCHEMA [{schema}]'", config=config
        )
        execute_sqlserver_sql(
            sql=f"CREATE TABLE [{database}].[{schema}].[raw_orders] (order_id INT, amount INT)",
            config=config,
        )
        execute_sqlserver_sql(
            sql=f"INSERT INTO [{database}].[{schema}].[raw_orders] VALUES (1, 10), (2, 30)",
            config=config,
        )
        project_toml: str = build_sqlserver_project_toml(
            project_name="target_database",
            schema_name=schema,
            config={**config, "database": database},
        ).replace("[targets.dev]\n", f'[targets.dev]\ndatabase = "{database}"\n')
        project_dir: Path = tmp_path / "target_database"
        builds: list[subprocess.CompletedProcess[str]] = []
        divisor: int
        view_extra: str
        table: str
        migration: str
        columns: str
        for divisor, view_extra, table, migration, columns in test_case.builds:
            (project_dir / "sql" / "models" / "fct_orders.sql").unlink(missing_ok=True)
            prepare_inline_project(
                tmp_path=tmp_path,
                project_name="target_database",
                repo_files={
                    "sqlbuild_project.toml": project_toml,
                    "sql/sources/raw.yml": "sources:\n  - name: raw_orders\n"
                    f"    description: Orders.\n    database: {database}\n"
                    f"    schema: {schema}\n    table: raw_orders\n",
                    "sql/functions/sql/half_amount.sql": _FUNCTION.format(divisor=divisor),
                    "sql/models/stg_orders.sql": _VIEW.format(extra=view_extra),
                    f"sql/models/{table}.sql": _TABLE.format(migration=migration, columns=columns),
                },
            )
            builds.append(run_sqb(command=("--no-color", "build"), project_dir=project_dir))
        build: subprocess.CompletedProcess[str]
        for build in builds:
            assert build.returncode == 0, build.stdout + build.stderr
        assert (
            fetch_sqlserver_rows(
                sql=f"SELECT order_id, half_amount FROM [{database}].[{schema}].[fct_orders] "
                "ORDER BY order_id",
                config=config,
            )
            == test_case.expected_old_name_rows
        )
        assert (
            fetch_sqlserver_rows(
                sql=f"SELECT name FROM [{database}].sys.views ORDER BY name", config=config
            )
            == test_case.expected_views
        )
    finally:
        execute_sqlserver_sql(
            sql=f"ALTER DATABASE [{database}] SET SINGLE_USER WITH ROLLBACK IMMEDIATE; "
            f"DROP DATABASE [{database}]",
            config=config,
        )
