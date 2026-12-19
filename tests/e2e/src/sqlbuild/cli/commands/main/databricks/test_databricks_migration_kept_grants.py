"""Real-warehouse e2e: a forced model migration that replaces a table keeps its grants and owner."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.databricks._test_types import (
    DatabricksMigrationKeptGrantsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.databricks.helpers import (
    build_databricks_project_toml,
    cleanup_databricks_schema,
    execute_databricks_sql,
    fetch_databricks_rows,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.databricks.helpers import build_unique_schema_name

_MODEL: str = (
    "MODEL (description 'Orders.', materialized incremental, incremental_strategy append"
    "{migration});\n\n"
    "SELECT order_id, amount_cents FROM VALUES {rows} AS source (order_id, amount_cents)\n"
)
_ROWS: str = "(1, 101), (2, 102), (3, 103)"


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksMigrationKeptGrantsE2ETestCase(
            description="a table owned by a group keeps that owner and its grants",
            grant_sql=(
                "GRANT SELECT ON TABLE {table} TO `account users`",
                "GRANT MODIFY ON TABLE {table} TO `account users`",
                "ALTER TABLE {table} OWNER TO `account users`",
            ),
            expected_owner="account users",
            expected_grants=frozenset({("account users", "SELECT"), ("account users", "MODIFY")}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_granted_table_when_a_forced_migration_replaces_it_then_grants_and_owner_are_kept(
    tmp_path: Path, test_case: DatabricksMigrationKeptGrantsE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_migration_grants")
    table: str = relation_name(schema_name=schema_name, name="orders_v2")
    models: Path = Path("sql") / "models"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="databricks_migration_grants",
        repo_files={
            "sqlbuild_project.toml": build_databricks_project_toml(
                project_name="databricks_migration_grants", schema_name=schema_name
            ),
            str(models / "orders.sql"): _MODEL.format(migration="", rows=_ROWS),
            str(models / "orders_v2.sql"): _MODEL.format(migration="", rows="(9, 909)"),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        for statement in test_case.grant_sql:
            execute_databricks_sql(schema_name=schema_name, sql=statement.format(table=table))
        (project_dir / models / "orders.sql").unlink()
        _ = (project_dir / models / "orders_v2.sql").write_text(
            _MODEL.format(migration=", migrate_from orders, migrate_force true", rows=_ROWS),
            encoding="utf-8",
        )

        migrated: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert migrated.returncode == 0, migrated.stdout + migrated.stderr
        assert fetch_databricks_rows(
            schema_name=schema_name, sql=f"SELECT MIN(order_id) FROM {table}"
        ) == ((1,),)
        assert fetch_databricks_rows(
            schema_name=schema_name,
            sql=(
                "SELECT table_owner FROM information_schema.tables "
                f"WHERE table_schema = '{schema_name}' AND table_name = 'orders_v2'"
            ),
        ) == ((test_case.expected_owner,),)
        assert test_case.expected_grants <= {
            (str(row[0]), str(row[1]))
            for row in fetch_databricks_rows(
                schema_name=schema_name, sql=f"SHOW GRANTS ON TABLE {table}"
            )
        }
    finally:
        cleanup_databricks_schema(schema_name=schema_name)
