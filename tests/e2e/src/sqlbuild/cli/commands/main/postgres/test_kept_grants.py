"""PostgreSQL e2e: a rebuilt table goes live with the grants and owner of the table it replaces."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresKeptGrantsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_ok,
    build_unique_schema_name,
    cleanup_postgres_schema,
    create_login_role,
    ensure_postgres_schema_ready,
    execute_postgres_sql,
    load_raw_orders,
    old_name_model_sql,
    postgres_table_access,
    reader_rows,
    write_migration_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

_TABLE_PRIVILEGES: tuple[str, ...] = (
    "DELETE",
    "INSERT",
    "REFERENCES",
    "SELECT",
    "TRIGGER",
    "TRUNCATE",
    "UPDATE",
)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresKeptGrantsE2ETestCase(
            description=(
                "a swapped table keeps every privilege and the column grants on columns it keeps"
            ),
            materialized="table",
            grant_sql=(
                f"GRANT {', '.join(_TABLE_PRIVILEGES)} ON {{table}} TO {{reader}}",
                "GRANT SELECT ON {table} TO PUBLIC",
                "GRANT UPDATE (amount_cents) ON {table} TO {reader} WITH GRANT OPTION",
                "GRANT SELECT (order_date) ON {table} TO {reader}",
            ),
            rebuild_command=("build",),
            rebuilt_columns="order_id, amount_cents",
            expected_owner="{user}",
            expected_grants=(
                *(f"{privilege}|{{reader}}|" for privilege in _TABLE_PRIVILEGES),
                "SELECT|PUBLIC|",
                "UPDATE|{reader}|amount_cents",
            ),
        ),
        PostgresKeptGrantsE2ETestCase(
            description="a fully refreshed table owned by another role keeps that owner",
            materialized="incremental",
            grant_sql=(
                "GRANT SELECT ON {table} TO {reader}",
                "ALTER TABLE {table} OWNER TO {owner}",
            ),
            rebuild_command=("build", "--full-refresh"),
            expected_owner="{owner}",
            expected_grants=("SELECT|{reader}|",),
        ),
        PostgresKeptGrantsE2ETestCase(
            description=(
                "an immediately promoted table drops the grant on a removed column, keeping the rest"
            ),
            materialized="table",
            grant_sql=(
                "GRANT SELECT ON {table} TO {reader}",
                "GRANT SELECT (order_date) ON {table} TO {reader}",
                "ALTER TABLE {table} OWNER TO {owner}",
            ),
            rebuild_command=("build",),
            rebuilt_columns="order_id, amount_cents",
            extra_config='\n[settings]\ntable_promotion_mode = "immediate"\n',
            expected_owner="{owner}",
            expected_grants=("SELECT|{reader}|",),
        ),
        PostgresKeptGrantsE2ETestCase(
            description="a table in a target schema named with capitals keeps its grants and owner",
            materialized="table",
            grant_sql=(
                "GRANT SELECT ON {table} TO {reader}",
                "ALTER TABLE {table} OWNER TO {owner}",
            ),
            rebuild_command=("build",),
            expected_owner="{owner}",
            expected_grants=("SELECT|{reader}|",),
            schema_prefix="Sqlbuild_Kept_Grants",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_granted_table_when_rebuilding_on_postgres_then_grants_and_owner_are_kept(
    tmp_path: Path,
    test_case: PostgresKeptGrantsE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix=test_case.schema_prefix)
    raw_schema_name: str = f"{schema_name.lower()}_raw"
    suffix: str = schema_name.rsplit("_", 1)[1]
    names: dict[str, str] = {
        "table": f"{schema_name}.orders",
        "reader": f"sqb_reader_{suffix}",
        "owner": f"sqb_owner_{suffix}",
        "user": str(postgres_e2e_config["user"]),
    }
    ensure_postgres_schema_ready(schema_name=schema_name, config=postgres_e2e_config)
    load_raw_orders(raw_schema_name=raw_schema_name, config=postgres_e2e_config)
    create_login_role(role=names["reader"], config=postgres_e2e_config)
    execute_postgres_sql(sql=f"CREATE ROLE {names['owner']}", config=postgres_e2e_config)
    try:
        project_dir: Path = write_migration_project(
            tmp_path=tmp_path,
            schema_name=schema_name,
            raw_schema_name=raw_schema_name,
            config=postgres_e2e_config,
            models={"orders": old_name_model_sql(materialized=test_case.materialized)},
            extra_config=test_case.extra_config,
        )
        _ = build_ok(project_dir)
        for statement in (
            f"GRANT USAGE ON SCHEMA {schema_name} TO {{reader}}",
            *test_case.grant_sql,
        ):
            execute_postgres_sql(sql=statement.format(**names), config=postgres_e2e_config)
        project_dir = write_migration_project(
            tmp_path=tmp_path,
            schema_name=schema_name,
            raw_schema_name=raw_schema_name,
            config=postgres_e2e_config,
            models={
                "orders": old_name_model_sql(
                    materialized=test_case.materialized, columns=test_case.rebuilt_columns
                )
            },
            extra_config=test_case.extra_config,
        )

        rebuild: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", *test_case.rebuild_command), project_dir=project_dir
        )

        assert rebuild.returncode == 0, rebuild.stdout + rebuild.stderr
        assert postgres_table_access(
            schema_name=schema_name.lower(), name="orders", config=postgres_e2e_config
        ) == (
            test_case.expected_owner.format(**names),
            tuple(
                sorted(
                    tuple(grant.format(**names).split("|")) for grant in test_case.expected_grants
                )
            ),
        )
        assert reader_rows(
            config=postgres_e2e_config,
            role=names["reader"],
            sql=f"SELECT count(*) FROM {names['table']}",
        ) == ((5,),)
    finally:
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)
        cleanup_postgres_schema(schema_name=raw_schema_name, config=postgres_e2e_config)
        for role in (names["reader"], names["owner"]):
            execute_postgres_sql(
                sql=f"DROP OWNED BY {role}; DROP ROLE {role}", config=postgres_e2e_config
            )
