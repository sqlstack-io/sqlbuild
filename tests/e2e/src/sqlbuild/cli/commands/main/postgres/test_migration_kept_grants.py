"""PostgreSQL e2e: a model migration that replaces an existing table keeps its grants and owner."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresMigrationKeptGrantsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    archive_names,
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


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresMigrationKeptGrantsE2ETestCase(
            description="a table owned by another role keeps that owner and its reader's grant",
            materialized="incremental",
            grant_sql=(
                "GRANT SELECT ON {table} TO {reader}",
                "ALTER TABLE {table} OWNER TO {owner}",
            ),
            expected_owner="{owner}",
            expected_grants=("SELECT|{reader}|",),
            expected_reader_rows=((5,),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_granted_table_when_a_forced_migration_replaces_it_then_grants_and_owner_are_kept(
    tmp_path: Path,
    test_case: PostgresMigrationKeptGrantsE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_migration_grants")
    raw_schema_name: str = f"{schema_name}_raw"
    suffix: str = schema_name.rsplit("_", 1)[1]
    names: dict[str, str] = {
        "table": f"{schema_name}.orders_v2",
        "reader": f"sqb_reader_{suffix}",
        "owner": f"sqb_owner_{suffix}",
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
            models={
                "orders": old_name_model_sql(materialized=test_case.materialized),
                "orders_v2": old_name_model_sql(materialized=test_case.materialized),
            },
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
                "orders_v2": old_name_model_sql(
                    materialized=test_case.materialized, migrate_from="orders", migrate_force=True
                )
            },
        )

        migrated: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert migrated.returncode == 0, migrated.stdout + migrated.stderr
        assert "forced_replace" in migrated.stdout + migrated.stderr, migrated.stdout
        assert (
            len(
                archive_names(
                    schema_name=schema_name, kind="migration_previous", config=postgres_e2e_config
                )
            )
            == 1
        )
        assert postgres_table_access(
            schema_name=schema_name, name="orders_v2", config=postgres_e2e_config
        ) == (
            test_case.expected_owner.format(**names),
            tuple(
                sorted(
                    tuple(grant.format(**names).split("|")) for grant in test_case.expected_grants
                )
            ),
        )
        assert (
            reader_rows(
                config=postgres_e2e_config,
                role=names["reader"],
                sql=f"SELECT count(*) FROM {names['table']}",
            )
            == test_case.expected_reader_rows
        )
    finally:
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)
        cleanup_postgres_schema(schema_name=raw_schema_name, config=postgres_e2e_config)
        for role in (names["reader"], names["owner"]):
            execute_postgres_sql(
                sql=f"DROP OWNED BY {role}; DROP ROLE {role}", config=postgres_e2e_config
            )
