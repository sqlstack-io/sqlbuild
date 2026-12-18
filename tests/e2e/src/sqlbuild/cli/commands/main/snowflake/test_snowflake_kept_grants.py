"""Real-warehouse e2e: a rebuilt table goes live with the grants and owner of the table it replaces."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.snowflake._test_types import (
    SnowflakeKeptGrantsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.snowflake.helpers import (
    build_snowflake_project_toml,
    cleanup_snowflake_schema,
    execute_snowflake_sql,
    fetch_snowflake_rows_as_role,
    relation_name,
    snowflake_table_grants,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import (
    build_snowflake_connection_config,
    build_unique_schema_name,
)

_ORDERS_MODEL: str = "MODEL (description 'Orders.', materialized table);\n\nSELECT 1 AS order_id\n"
_ROLE_SETUP: tuple[str, ...] = (
    'CREATE ROLE "{reader}"',
    'CREATE ROLE "{owner}"',
    'GRANT ROLE "{reader}" TO ROLE {role}',
    'GRANT ROLE "{owner}" TO ROLE {role}',
    'GRANT USAGE ON DATABASE {database} TO ROLE "{reader}"',
    'GRANT USAGE ON SCHEMA {database}.{schema} TO ROLE "{reader}"',
    'GRANT USAGE ON WAREHOUSE {warehouse} TO ROLE "{reader}"',
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeKeptGrantsE2ETestCase(
            description="a rebuilt table keeps every privilege on it",
            grant_sql=(
                'GRANT SELECT, INSERT, UPDATE, DELETE, TRUNCATE ON TABLE {table} TO ROLE "{reader}"',
            ),
            expected_grants=(
                "DELETE|ROLE|{reader}",
                "INSERT|ROLE|{reader}",
                "OWNERSHIP|ROLE|{role}",
                "SELECT|ROLE|{reader}",
                "TRUNCATE|ROLE|{reader}",
                "UPDATE|ROLE|{reader}",
            ),
        ),
        SnowflakeKeptGrantsE2ETestCase(
            description="a rebuilt table owned by another role keeps that owner and its grants",
            grant_sql=(
                'GRANT SELECT ON TABLE {table} TO ROLE "{reader}"',
                'GRANT OWNERSHIP ON TABLE {table} TO ROLE "{owner}" COPY CURRENT GRANTS',
            ),
            expected_grants=(
                "OWNERSHIP|ROLE|{owner}",
                "SELECT|ROLE|{reader}",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_granted_table_when_rebuilding_on_snowflake_then_grants_and_owner_are_kept(
    tmp_path: Path, test_case: SnowflakeKeptGrantsE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_grants")
    suffix: str = schema_name.rsplit("_", 1)[1]
    config: dict[str, object] = build_snowflake_connection_config(schema=schema_name)
    names: dict[str, str] = {
        "table": relation_name(schema_name=schema_name, name="ORDERS"),
        "reader": f"SQB_READER_{suffix}",
        "owner": f"SQB_OWNER_{suffix}",
        "role": str(config["role"]).upper(),
        "database": str(config["database"]),
        "schema": schema_name,
        "warehouse": str(config["warehouse"]),
    }
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_kept_grants",
        repo_files={
            "sqlbuild_project.toml": build_snowflake_project_toml(
                project_name="snowflake_kept_grants", schema_name=schema_name
            ),
            "sql/models/orders.sql": _ORDERS_MODEL,
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        for statement in (*_ROLE_SETUP, *test_case.grant_sql):
            execute_snowflake_sql(schema_name=schema_name, sql=statement.format(**names))
        (project_dir / "sql" / "models" / "orders.sql").write_text(
            _ORDERS_MODEL.replace(
                "SELECT 1 AS order_id", "SELECT 1 AS order_id, 'placed' AS status"
            ),
            encoding="utf-8",
        )

        rebuild: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert rebuild.returncode == 0, rebuild.stdout + rebuild.stderr
        assert snowflake_table_grants(schema_name=schema_name, name="ORDERS") == tuple(
            sorted(tuple(grant.format(**names).split("|")) for grant in test_case.expected_grants)
        )
        assert fetch_snowflake_rows_as_role(
            schema_name=schema_name,
            role=names["reader"],
            sql=f"SELECT order_id FROM {names['table']}",
        ) == ((1,),)
    finally:
        cleanup_snowflake_schema(schema_name=schema_name)
        for role in (names["reader"], names["owner"]):
            execute_snowflake_sql(schema_name=schema_name, sql=f'DROP ROLE IF EXISTS "{role}"')
