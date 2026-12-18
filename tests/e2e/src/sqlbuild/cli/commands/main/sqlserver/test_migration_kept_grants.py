"""SQL Server e2e: a model migration that replaces an existing table keeps its permissions and owner."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    SqlServerMigrationKeptGrantsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    execute_sqlserver_sql,
    sqlserver_rows_as_user,
    sqlserver_table_access,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_MODEL: str = (
    "MODEL (description 'Orders.', materialized incremental, incremental_strategy append"
    "{migration});\n\n"
    "SELECT order_id, amount_cents FROM (VALUES {rows}) AS source (order_id, amount_cents)\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerMigrationKeptGrantsE2ETestCase(
            description="a table owned by another user keeps that owner, its grants and denies",
            grant_sql=(
                "ALTER AUTHORIZATION ON OBJECT::{table} TO [{owner}]",
                "GRANT SELECT ON OBJECT::{table} TO [{reader}]",
                "DENY DELETE ON OBJECT::{table} TO [{reader}]",
            ),
            expected_owner="{owner}",
            expected_grants=("DENY|DELETE|{reader}|", "GRANT|SELECT|{reader}|"),
        ),
        SqlServerMigrationKeptGrantsE2ETestCase(
            description="a table the build owns keeps its column and table grants",
            grant_sql=(
                "GRANT SELECT ON OBJECT::{table} TO [{reader}]",
                "GRANT UPDATE ([amount_cents]) ON OBJECT::{table} TO [{reader}]",
            ),
            expected_owner="",
            expected_grants=("GRANT|SELECT|{reader}|", "GRANT|UPDATE|{reader}|amount_cents"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_granted_table_when_a_forced_migration_replaces_it_then_grants_and_owner_are_kept(
    tmp_path: Path, test_case: SqlServerMigrationKeptGrantsE2ETestCase
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_migration_grants")
    suffix: str = schema_name.rsplit("_", 1)[1]
    names: dict[str, str] = {
        "table": f"[{schema_name}].[orders_v2]",
        "reader": f"sqb_reader_{suffix}",
        "owner": f"sqb_owner_{suffix}",
    }
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    for user in (names["reader"], names["owner"]):
        execute_sqlserver_sql(sql=f"CREATE USER [{user}] WITHOUT LOGIN", config=config)
    models: Path = Path("sql") / "models"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="sqlserver_migration_grants",
        repo_files={
            "sqlbuild_project.toml": build_sqlserver_project_toml(
                project_name="sqlserver_migration_grants", schema_name=schema_name, config=config
            ),
            str(models / "orders.sql"): _MODEL.format(
                migration="", rows="(1, 101), (2, 102), (3, 103)"
            ),
            str(models / "orders_v2.sql"): _MODEL.format(migration="", rows="(9, 909)"),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        for statement in test_case.grant_sql:
            execute_sqlserver_sql(sql=statement.format(**names), config=config)
        (project_dir / models / "orders.sql").unlink()
        _ = (project_dir / models / "orders_v2.sql").write_text(
            _MODEL.format(
                migration=", migrate_from orders, migrate_force true",
                rows="(1, 101), (2, 102), (3, 103)",
            ),
            encoding="utf-8",
        )

        migrated: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert migrated.returncode == 0, migrated.stdout + migrated.stderr
        assert sqlserver_table_access(schema_name=schema_name, name="orders_v2", config=config) == (
            test_case.expected_owner.format(**names),
            tuple(
                sorted(
                    tuple(grant.format(**names).split("|")) for grant in test_case.expected_grants
                )
            ),
        )
        assert sqlserver_rows_as_user(
            user=names["reader"], sql=f"SELECT MIN(order_id) FROM {names['table']}", config=config
        ) == ((1,),)
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)
        for user in (names["reader"], names["owner"]):
            execute_sqlserver_sql(sql=f"DROP USER IF EXISTS [{user}]", config=config)
