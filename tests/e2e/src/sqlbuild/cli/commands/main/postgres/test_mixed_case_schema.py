"""PostgreSQL e2e: a target schema named with capitals is folded like any unquoted name."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresMixedCaseSchemaE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_ok,
    build_unique_schema_name,
    cleanup_postgres_schema,
    execute_postgres_sql,
    fetch_postgres_rows,
    load_raw_orders,
    old_name_model_sql,
    write_migration_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresMixedCaseSchemaE2ETestCase(
            description="a table model rebuilds in place",
            materialized="table",
            rebuilt_columns="order_id, amount_cents",
            expected_rows=((1, 101), (2, 102), (3, 103), (4, 104), (5, 105)),
        ),
        PostgresMixedCaseSchemaE2ETestCase(
            description="an incremental model writes into its existing table",
            materialized="incremental",
            rebuilt_columns="order_id, order_date, amount_cents + 0 AS amount_cents",
            expected_rows=((1, 101), (2, 102), (3, 103), (4, 104), (5, 105)),
        ),
        PostgresMixedCaseSchemaE2ETestCase(
            description="a view model is replaced",
            materialized="view",
            rebuilt_columns="order_id, order_date, amount_cents + 0 AS amount_cents",
            expected_rows=((1, 101), (2, 102), (3, 103), (4, 104), (5, 105)),
        ),
        PostgresMixedCaseSchemaE2ETestCase(
            description="an incremental model ignores a same-named table in a quoted schema",
            materialized="incremental",
            rebuilt_columns="order_id, order_date, amount_cents + 0 AS amount_cents",
            expected_rows=((1, 101), (2, 102), (3, 103), (4, 104), (5, 105)),
            quoted_schema_objects="CREATE TABLE orders (other_id INTEGER, note TEXT)",
        ),
        PostgresMixedCaseSchemaE2ETestCase(
            description="a table model rebuilds in a schema with a non-ASCII capital",
            materialized="table",
            rebuilt_columns="order_id, amount_cents",
            expected_rows=((1, 101), (2, 102), (3, 103), (4, 104), (5, 105)),
            schema_prefix="SqlbuildÜnits",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_mixed_case_target_schema_when_rebuilding_on_postgres_then_model_is_replaced(
    tmp_path: Path,
    test_case: PostgresMixedCaseSchemaE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix=test_case.schema_prefix)
    raw_schema_name: str = f"{schema_name.lower()}_raw"
    load_raw_orders(raw_schema_name=raw_schema_name, config=postgres_e2e_config)
    try:
        execute_postgres_sql(
            sql=f'CREATE SCHEMA "{schema_name}" {test_case.quoted_schema_objects}',
            config=postgres_e2e_config,
        )
        project_dir: Path = write_migration_project(
            tmp_path=tmp_path,
            schema_name=schema_name,
            raw_schema_name=raw_schema_name,
            config=postgres_e2e_config,
            models={"orders": old_name_model_sql(materialized=test_case.materialized)},
        )
        _ = build_ok(project_dir)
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
        )

        rebuild: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert rebuild.returncode == 0, rebuild.stdout + rebuild.stderr
        assert (
            fetch_postgres_rows(
                sql=f"SELECT order_id, amount_cents FROM {schema_name}.orders ORDER BY 1",
                config=postgres_e2e_config,
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)
        cleanup_postgres_schema(schema_name=f'"{schema_name}"', config=postgres_e2e_config)
        cleanup_postgres_schema(schema_name=raw_schema_name, config=postgres_e2e_config)
