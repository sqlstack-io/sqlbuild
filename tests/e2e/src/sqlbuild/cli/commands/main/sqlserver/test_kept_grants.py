"""SQL Server e2e: a rebuilt table goes live with the permissions and owner of the table it replaces."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    SqlServerKeptGrantsE2ETestCase,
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
    "MODEL (description 'Orders.', materialized table);\n\n"
    "SELECT {columns} FROM (VALUES (1, 101, 'placed'), (2, 102, 'shipped')) "
    "AS source (order_id, amount_cents, status)\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerKeptGrantsE2ETestCase(
            description=(
                "a swapped table keeps every grant and deny, and column permissions it still has"
            ),
            grant_sql=(
                "GRANT SELECT, INSERT, DELETE, REFERENCES, ALTER ON OBJECT::{table} TO [{reader}]",
                "GRANT VIEW DEFINITION ON OBJECT::{table} TO [{reader}] WITH GRANT OPTION",
                "DENY TAKE OWNERSHIP ON OBJECT::{table} TO [{reader}]",
                "GRANT UPDATE ([amount_cents]) ON OBJECT::{table} TO [{reader}]",
                "GRANT UPDATE ([region]) ON OBJECT::{table} TO [{reader}]",
            ),
            rebuild_command=("build",),
            expected_owner="",
            expected_grants=(
                "DENY|TAKE OWNERSHIP|{reader}|",
                "GRANT|ALTER|{reader}|",
                "GRANT|DELETE|{reader}|",
                "GRANT|INSERT|{reader}|",
                "GRANT|REFERENCES|{reader}|",
                "GRANT|SELECT|{reader}|",
                "GRANT|UPDATE|{reader}|amount_cents",
                "GRANT_WITH_GRANT_OPTION|VIEW DEFINITION|{reader}|",
            ),
        ),
        SqlServerKeptGrantsE2ETestCase(
            description="a table owned by another user keeps that owner and its grants",
            grant_sql=(
                "ALTER AUTHORIZATION ON OBJECT::{table} TO [{owner}]",
                "GRANT SELECT ON OBJECT::{table} TO [{reader}]",
            ),
            rebuild_command=("build",),
            expected_owner="{owner}",
            expected_grants=("GRANT|SELECT|{reader}|",),
        ),
        SqlServerKeptGrantsE2ETestCase(
            description=(
                "an immediately promoted table keeps its owner and grants, less a removed column's"
            ),
            grant_sql=(
                "ALTER AUTHORIZATION ON OBJECT::{table} TO [{owner}]",
                "GRANT UPDATE ([region]) ON OBJECT::{table} TO [{reader}]",
                "GRANT SELECT ON OBJECT::{table} TO [{reader}]",
            ),
            rebuild_command=("build",),
            extra_config='\n[settings]\ntable_promotion_mode = "immediate"\n',
            expected_owner="{owner}",
            expected_grants=("GRANT|SELECT|{reader}|",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_granted_table_when_rebuilding_on_sqlserver_then_grants_and_owner_are_kept(
    tmp_path: Path, test_case: SqlServerKeptGrantsE2ETestCase
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_kept_grants")
    suffix: str = schema_name.rsplit("_", 1)[1]
    names: dict[str, str] = {
        "table": f"[{schema_name}].[orders]",
        "reader": f"sqb_reader_{suffix}",
        "owner": f"sqb_owner_{suffix}",
    }
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    for user in (names["reader"], names["owner"]):
        execute_sqlserver_sql(sql=f"CREATE USER [{user}] WITHOUT LOGIN", config=config)
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="sqlserver_kept_grants",
        repo_files={
            "sqlbuild_project.toml": build_sqlserver_project_toml(
                project_name="sqlserver_kept_grants", schema_name=schema_name, config=config
            )
            + test_case.extra_config,
            "sql/models/orders.sql": _MODEL.format(
                columns="order_id, amount_cents, status, 'north' AS region"
            ),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        for statement in test_case.grant_sql:
            execute_sqlserver_sql(sql=statement.format(**names), config=config)
        (project_dir / "sql" / "models" / "orders.sql").write_text(
            _MODEL.format(columns=test_case.rebuilt_columns), encoding="utf-8"
        )

        rebuild: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", *test_case.rebuild_command), project_dir=project_dir
        )

        assert rebuild.returncode == 0, rebuild.stdout + rebuild.stderr
        assert sqlserver_table_access(schema_name=schema_name, name="orders", config=config) == (
            test_case.expected_owner.format(**names),
            tuple(
                sorted(
                    tuple(grant.format(**names).split("|")) for grant in test_case.expected_grants
                )
            ),
        )
        assert sqlserver_rows_as_user(
            user=names["reader"], sql=f"SELECT COUNT(*) FROM {names['table']}", config=config
        ) == ((2,),)
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)
        for user in (names["reader"], names["owner"]):
            execute_sqlserver_sql(sql=f"DROP USER IF EXISTS [{user}]", config=config)
