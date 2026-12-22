"""Helpers for Postgres CLI e2e tests."""

from __future__ import annotations

import json
import re
import signal
import subprocess
import sys
import threading
import time
import uuid
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any

import duckdb
import pytest

from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import ChangedWarehouse
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import prepare_changed_project
from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    InterruptedLockedBuild,
    PostgresExportedDelivery,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    prepare_source_loader_strategies,
    prepare_waffle_shop,
    run_sqb,
    sink_delivery_project,
    stringify_warehouse_rows,
)


def build_unique_schema_name(*, prefix: str) -> str:
    suffix: str = uuid.uuid4().hex[:10]
    return f"{prefix}_{suffix}"


def postgres_dbt_core_executable() -> str:
    """Return a dbt-core executable for Postgres dbt tests, skipping otherwise.

    dbt Fusion does not support the Postgres adapter, so these tests must pin to
    the dbt-core CLI installed in the project virtual environment rather than
    honoring any DBT_EXECUTABLE override that may point at Fusion.
    """

    candidate: Path = Path(sys.prefix) / "bin" / "dbt"
    candidate_actions: dict[bool, Callable[[Path], str]] = {
        False: _skip_missing_postgres_dbt_core,
        True: _validate_postgres_dbt_core,
    }
    return candidate_actions[candidate.exists()](candidate)


def _skip_missing_postgres_dbt_core(candidate: Path) -> str:
    del candidate
    pytest.skip("dbt-core CLI is not installed in the project virtual environment")


def _validate_postgres_dbt_core(candidate: Path) -> str:
    result: subprocess.CompletedProcess[str] = subprocess.run(
        (str(candidate), "--version"),
        capture_output=True,
        check=False,
        text=True,
    )
    output: str = result.stdout + result.stderr
    validation_actions: dict[tuple[bool, bool], Callable[[Path, str], str]] = {
        (False, False): _return_postgres_dbt_core,
        (False, True): _skip_postgres_dbt_fusion,
        (True, False): _skip_unrunnable_postgres_dbt_core,
        (True, True): _skip_unrunnable_postgres_dbt_core,
    }
    return validation_actions[(result.returncode != 0, "fusion" in output.lower())](
        candidate, output
    )


def _return_postgres_dbt_core(candidate: Path, output: str) -> str:
    del output
    return str(candidate)


def _skip_postgres_dbt_fusion(candidate: Path, output: str) -> str:
    del candidate, output
    pytest.skip("project virtual environment dbt resolves to Fusion, which lacks Postgres")


def _skip_unrunnable_postgres_dbt_core(candidate: Path, output: str) -> str:
    del candidate
    pytest.skip(f"dbt-core CLI is not runnable: {output}")


def postgres_dbt_env(*, password: str) -> dict[str, str]:
    """Return the subprocess env for Postgres dbt tests pinned to dbt-core."""

    return {
        "DBT_POSTGRES_PASSWORD": password,
        "DBT_EXECUTABLE": postgres_dbt_core_executable(),
    }


def build_postgres_project_toml(
    *,
    project_name: str,
    schema_name: str,
    config: dict[str, object],
) -> str:
    return (
        f'name = "{project_name}"\n'
        'adapter = "postgres"\n'
        'default_target = "dev"\n\n'
        "[connection]\n"
        f'host = "{config["host"]}"\n'
        f"port = {config['port']}\n"
        f'dbname = "{config["dbname"]}"\n'
        f'user = "{config["user"]}"\n'
        f'password = "{config["password"]}"\n\n'
        "[targets.dev]\n"
        f'schema = "{schema_name}"\n'
        'defer_sources_to = "dev"\n\n'
        "[defaults]\n"
        'materialized = "table"\n'
    )


def build_postgres_source_deferral_project_toml(
    *, project_name: str, dev_schema_name: str, prod_schema_name: str, config: dict[str, object]
) -> str:
    return (
        f'name = "{project_name}"\n'
        'adapter = "postgres"\n'
        'default_target = "dev"\n\n'
        "[connection]\n"
        f'host = "{config["host"]}"\n'
        f"port = {config['port']}\n"
        f'dbname = "{config["dbname"]}"\n'
        f'user = "{config["user"]}"\n'
        f'password = "{config["password"]}"\n\n'
        "[targets.dev]\n"
        f'schema = "{dev_schema_name}"\n'
        'defer_sources_to = "prod"\n\n'
        "[targets.prod]\n"
        f'schema = "{prod_schema_name}"\n\n'
        "[defaults]\n"
        'materialized = "table"\n'
    )


def ensure_postgres_schema_ready(*, schema_name: str, config: dict[str, object]) -> None:
    adapter: PostgresAdapter = PostgresAdapter()
    connection: Any = adapter.connect(config)
    try:
        adapter.execute(connection=connection, sql=f"CREATE SCHEMA IF NOT EXISTS {schema_name}")
    finally:
        adapter.close(connection)


def cleanup_postgres_schema(*, schema_name: str, config: dict[str, object]) -> None:
    adapter: PostgresAdapter = PostgresAdapter()
    connection: Any = adapter.connect(config)
    try:
        adapter.execute(connection=connection, sql=f"DROP SCHEMA IF EXISTS {schema_name} CASCADE")
    finally:
        adapter.close(connection)


def fetch_postgres_rows(*, sql: str, config: dict[str, object]) -> tuple[tuple[object, ...], ...]:
    adapter: PostgresAdapter = PostgresAdapter()
    connection: Any = adapter.connect(config)
    try:
        cursor: Any = adapter.execute(connection=connection, sql=sql)
        return tuple(tuple(row) for row in cursor.fetchall())
    finally:
        adapter.close(connection)


def execute_postgres_sql(*, sql: str, config: dict[str, object]) -> None:
    adapter: PostgresAdapter = PostgresAdapter()
    connection: Any = adapter.connect(config)
    try:
        adapter.execute(connection=connection, sql=sql)
    finally:
        adapter.close(connection)


def prepare_postgres_changed_project(
    *, tmp_path: Path, config: dict[str, object]
) -> tuple[Path, ChangedWarehouse]:
    """The DuckShop changed-builds edge case in fresh Postgres schemas, with raw tables loaded."""

    schema: str = build_unique_schema_name(prefix="changed")
    raw: str = build_unique_schema_name(prefix="changed_raw")
    warehouse: ChangedWarehouse = ChangedWarehouse(
        name="postgres",
        project_toml=(
            'name = "changed_builds"\nadapter = "postgres"\ndefault_target = "dev"\n\n'
            "[connection]\n"
            f'host = "{config["host"]}"\nport = {config["port"]}\n'
            f'dbname = "{config["dbname"]}"\nuser = "{config["user"]}"\n'
            f'password = "{config["password"]}"\n\n[targets.dev]\nschema = "{schema}"\n'
        ),
        warehouse_file="",
        raw_tables_sql=(
            f"CREATE SCHEMA {raw}",
            f"CREATE TABLE {raw}.orders AS SELECT 1 AS order_id, 1 AS customer_id, 1 AS load_id",
            f"CREATE TABLE {raw}.customers AS SELECT 1 AS customer_id, 1 AS load_id",
        ),
        consumption_table=f"{schema}._sqlbuild_consumption",
        orders_table=f"{raw}.orders",
        customers_table=f"{raw}.customers",
        slow_scan_cte="scan AS (SELECT generate_series(1, 2000000000) AS i)",
        execute=lambda _path, sql: _postgres_changed_rows(config, sql),
        after_kill_sql=(
            "SELECT pg_terminate_backend(pid, 30000) FROM pg_stat_activity "
            f"WHERE pid <> pg_backend_pid() AND query LIKE '%{schema}.%'",
        ),
    )
    project_dir: Path = prepare_changed_project(tmp_path=tmp_path, warehouse=warehouse)
    sources: Path = project_dir / "sql/sources/raw.yml"
    sources.write_text(
        sources.read_text(encoding="utf-8").replace("schema: raw", f"schema: {raw}"),
        encoding="utf-8",
    )
    return project_dir, warehouse


def _postgres_changed_rows(config: dict[str, object], sql: str) -> list[tuple[object, ...]]:
    adapter: PostgresAdapter = PostgresAdapter()
    connection: Any = adapter.connect(config)
    try:
        cursor: Any = adapter.execute(connection=connection, sql=sql)
        fetch: dict[bool, Callable[[], list[tuple[object, ...]]]] = {
            True: lambda: [tuple(row) for row in cursor.fetchall()],
            False: list,
        }
        return fetch[cursor.description is not None]()
    finally:
        adapter.close(connection)


def relation_name(*, schema_name: str, name: str) -> str:
    return f"{schema_name}.{name}"


def assert_current_postgres_snapshot_rows_from_case(
    *,
    schema_name: str,
    config: dict[str, object],
    expected_rows: tuple[tuple[object, ...], ...],
) -> None:
    assert_current_postgres_snapshot_rows(
        schema_name=schema_name,
        config=config,
        expected_rows=expected_rows,
    )


def assert_current_postgres_snapshot_rows(
    *,
    schema_name: str,
    config: dict[str, object],
    expected_rows: tuple[tuple[object, ...], ...],
) -> None:
    rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=(
            "SELECT customer_id, region_id, plan, "
            "CAST(effective_from AS DATE), CAST(effective_to AS DATE) "
            f"FROM {relation_name(schema_name=schema_name, name='current_customer_snapshot')} "
            "ORDER BY customer_id, region_id, effective_from"
        ),
        config=config,
    )
    assert stringify_warehouse_rows(rows) == expected_rows


def assert_postgres_snapshot_matrix_rows(
    *,
    schema_name: str,
    config: dict[str, object],
    expected_current_rows: tuple[tuple[object, ...], ...],
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...],
    expected_historical_check_rows: tuple[tuple[object, ...], ...],
) -> None:
    assert_current_postgres_snapshot_rows(
        schema_name=schema_name,
        config=config,
        expected_rows=expected_current_rows,
    )
    historical_timestamp_rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=(
            "SELECT customer_id, plan, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            f"FROM {relation_name(schema_name=schema_name, name='historical_customer_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
        config=config,
    )
    historical_check_rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=(
            "SELECT customer_id, status, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            f"FROM {relation_name(schema_name=schema_name, name='historical_membership_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
        config=config,
    )
    assert stringify_warehouse_rows(historical_timestamp_rows) == expected_historical_timestamp_rows
    assert stringify_warehouse_rows(historical_check_rows) == expected_historical_check_rows


def assert_postgres_snapshot_apply_rows(
    *,
    schema_name: str,
    config: dict[str, object],
    expected_current_check_rows: tuple[tuple[object, ...], ...],
    expected_current_delete_rows: tuple[tuple[object, ...], ...],
    expected_historical_timestamp_rows: tuple[tuple[object, ...], ...],
    expected_historical_check_rows: tuple[tuple[object, ...], ...],
) -> None:
    current_check_rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=(
            "SELECT customer_id, status, valid_to IS NULL "
            f"FROM {relation_name(schema_name=schema_name, name='current_check_snapshot')} "
            "ORDER BY customer_id, status, valid_to IS NULL"
        ),
        config=config,
    )
    current_delete_rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=(
            "SELECT customer_id, plan, valid_to IS NULL "
            f"FROM {relation_name(schema_name=schema_name, name='current_delete_snapshot')} "
            "ORDER BY customer_id, plan, valid_to IS NULL"
        ),
        config=config,
    )
    historical_timestamp_rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=(
            "SELECT customer_id, plan, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            f"FROM {relation_name(schema_name=schema_name, name='historical_timestamp_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
        config=config,
    )
    historical_check_rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=(
            "SELECT customer_id, status, CAST(valid_from AS DATE), CAST(valid_to AS DATE) "
            f"FROM {relation_name(schema_name=schema_name, name='historical_check_snapshot')} "
            "ORDER BY customer_id, valid_from"
        ),
        config=config,
    )
    assert stringify_warehouse_rows(current_check_rows) == expected_current_check_rows
    assert stringify_warehouse_rows(current_delete_rows) == expected_current_delete_rows
    assert stringify_warehouse_rows(historical_timestamp_rows) == expected_historical_timestamp_rows
    assert stringify_warehouse_rows(historical_check_rows) == expected_historical_check_rows


def prepare_postgres_waffle_shop(*, tmp_path: Path, config: dict[str, object]) -> tuple[Path, str]:
    """Copy waffle shop to tmp dir and wire it to a unique Postgres schema."""

    schema_name: str = build_unique_schema_name(prefix="sqb_waffle")
    project_dir: Path = prepare_waffle_shop(tmp_path)

    (project_dir / "sql" / "functions" / "sql" / "customer_orders.sql").unlink(missing_ok=True)
    (project_dir / "sql" / "functions" / "python" / "is_completed_order_py.py").unlink(
        missing_ok=True
    )
    (project_dir / "tests" / "unit" / "test_customer_orders_table_fn.sql").unlink(missing_ok=True)
    (project_dir / "sql" / "models" / "marts" / "daily_order_partitioned.sql").unlink(
        missing_ok=True
    )
    (project_dir / "tests" / "unit" / "test_is_completed_order_udf.sql").unlink(missing_ok=True)
    is_completed_order_path: Path = (
        project_dir / "sql" / "functions" / "sql" / "is_completed_order.sql"
    )
    is_completed_order_path.write_text(
        is_completed_order_path.read_text(encoding="utf-8")
        .replace("STRING", "TEXT")
        .replace("order_status = 'completed'", "SELECT order_status = 'completed'"),
        encoding="utf-8",
    )

    fact_orders_path: Path = project_dir / "sql" / "models" / "marts" / "fact_orders.sql"
    fact_orders_path.write_text(
        fact_orders_path.read_text(encoding="utf-8").replace(
            '__udf("is_completed_order_py")(o.status) AS is_completed_order_py,',
            '__udf("is_completed_order")(o.status) AS is_completed_order_py,',
        ),
        encoding="utf-8",
    )
    project_file_path: Path = project_dir / "sqlbuild_project.toml"
    project_file_path.write_text(
        'name = "waffle_shop"\n'
        'adapter = "postgres"\n'
        'default_target = "dev"\n\n'
        "[connection]\n"
        f'host = "{config["host"]}"\n'
        f"port = {config['port']}\n"
        f'dbname = "{config["dbname"]}"\n'
        f'user = "{config["user"]}"\n'
        f'password = "{config["password"]}"\n\n'
        "[settings]\n"
        'default_audit_severity = "warn"\n\n'
        "[defaults]\n"
        'materialized = "table"\n\n'
        "[targets.dev]\n"
        f'schema = "{schema_name}"\n'
        'defer_sources_to = "dev"\n\n'
        "[path_defaults.staging]\n"
        'materialized = "view"\n',
        encoding="utf-8",
    )
    return project_dir, schema_name


def prepare_postgres_source_loader_strategies(
    *, tmp_path: Path, config: dict[str, object]
) -> tuple[Path, str]:
    """Prepare source-loader strategy fixture wired to a unique Postgres schema."""

    schema_name: str = build_unique_schema_name(prefix="sqb_load")
    project_dir: Path = prepare_source_loader_strategies(
        tmp_path=tmp_path,
        project_toml=build_postgres_project_toml(
            project_name="source_loader_strategies",
            schema_name=schema_name,
            config=config,
        ),
    )
    return project_dir, schema_name


def prepare_postgres_dbt_seed_change_workspace(
    *, tmp_path: Path, schema_name: str, config: dict[str, object]
) -> Path:
    """Write a pure dbt seed-backed model chain on a Postgres dbt profile.

    Chain: seed raw_orders -> stg_orders -> fct_orders. Returns the SQLBuild twin dir.
    """

    workspace: Path = tmp_path / "pg_seed_change"
    dbt_project_dir: Path = workspace / "dbt_project"
    profiles_dir: Path = workspace / "profiles"
    sqlbuild_project_dir: Path = workspace / "sqlbuild_project"
    dbt_models_dir: Path = dbt_project_dir / "models"
    dbt_seeds_dir: Path = dbt_project_dir / "seeds"
    dbt_models_dir.mkdir(parents=True)
    dbt_seeds_dir.mkdir(parents=True)
    profiles_dir.mkdir(parents=True)
    sqlbuild_project_dir.mkdir(parents=True)
    (profiles_dir / "profiles.yml").write_text(
        "analytics:\n"
        "  target: dev\n"
        "  outputs:\n"
        "    dev:\n"
        "      type: postgres\n"
        f"      host: {config['host']}\n"
        f"      port: {config['port']}\n"
        f"      dbname: {config['dbname']}\n"
        f"      user: {config['user']}\n"
        "      pass: \"{{ env_var('DBT_POSTGRES_PASSWORD') }}\"\n"
        f"      schema: {schema_name}\n",
        encoding="utf-8",
    )
    (dbt_project_dir / "dbt_project.yml").write_text(
        "name: analytics\n"
        "version: '1.0'\n"
        "profile: analytics\n"
        "model-paths: ['models']\n"
        "seed-paths: ['seeds']\n"
        "models:\n"
        "  analytics:\n"
        "    +materialized: table\n",
        encoding="utf-8",
    )
    (dbt_seeds_dir / "raw_orders.csv").write_text(
        "order_id,amount\n1,25\n2,20\n3,30\n", encoding="utf-8"
    )
    (dbt_models_dir / "stg_orders.sql").write_text(
        "select order_id, amount from {{ ref('raw_orders') }}\n", encoding="utf-8"
    )
    (dbt_models_dir / "fct_orders.sql").write_text(
        "select count(*) as order_count, sum(amount) as total_amount "
        "from {{ ref('stg_orders') }}\n",
        encoding="utf-8",
    )
    (sqlbuild_project_dir / "sqlbuild_project.toml").write_text(
        'name = "pg_seed_change"\n'
        'adapter = "postgres"\n'
        'default_target = "dev"\n'
        "[connection]\n"
        f'host = "{config["host"]}"\n'
        f"port = {config['port']}\n"
        f'dbname = "{config["dbname"]}"\n'
        f'user = "{config["user"]}"\n'
        f'password = "{config["password"]}"\n'
        "[targets.dev]\n"
        f'schema = "{schema_name}"\n'
        "[dbt]\n"
        'project_dir = "../dbt_project"\n'
        'profiles_dir = "../profiles"\n'
        'target_path = "../dbt_project/target"\n',
        encoding="utf-8",
    )
    return sqlbuild_project_dir


def append_postgres_dbt_seed_change_order(*, project_dir: Path, order_id: int, amount: int) -> None:
    """Append one row to the Postgres seed-change raw_orders seed."""

    seed_path: Path = project_dir.parent / "dbt_project" / "seeds" / "raw_orders.csv"
    seed_path.write_text(
        seed_path.read_text(encoding="utf-8") + f"{order_id},{amount}\n",
        encoding="utf-8",
    )


ORIGIN_MODEL: str = "stg_orders"
DESTINATION_MODEL: str = "stg_customer_orders"
_JANITOR_CONFIG: str = "\n[janitor]\nenabled = true\narchive_retention_days = 0\n"
_MIGRATION_TEXT_COLUMNS: tuple[str, ...] = (
    "event_id",
    "target_name",
    "origin_model",
    "origin_database",
    "origin_schema",
    "origin_name",
    "destination_model",
    "destination_database",
    "destination_schema",
    "destination_name",
    "origin_version_hash",
    "discovery",
    "decision",
    "run_id",
)


def orders_sql(*, migrate_from: str = "", where: str = "") -> str:
    """Return an incremental orders model with an optional forced migration header."""

    migration: str = {"": ""}.get(
        migrate_from, f'  migrate_from "{migrate_from}",\n  migrate_force true,\n'
    )
    return (
        "MODEL (description 'Test model.',\n"
        "  materialized incremental,\n"
        "  incremental_strategy delete_insert,\n"
        "  unique_key order_id,\n"
        "  cursor order_date,\n"
        "  cursor_type timestamp,\n"
        "  cursor_grain day,\n"
        '  cursor_start "2026-01-01",\n'
        f"{migration}"
        ");\n\n"
        f'SELECT order_id, order_date, amount_cents FROM __source("raw_orders"){where}\n'
    )


def report_view_sql() -> str:
    """Return a project view that reads the destination by name."""

    return (
        'MODEL (description "Test model.", '
        f'materialized view);\n\nSELECT order_id FROM __ref("{DESTINATION_MODEL}")\n'
    )


def write_migration_project(
    *,
    tmp_path: Path,
    schema_name: str,
    raw_schema_name: str,
    config: dict[str, object],
    models: dict[str, str],
    extra_config: str = "",
) -> Path:
    """Write a Postgres project whose sources live outside the managed schema."""

    files: dict[str, str] = {
        "sqlbuild_project.toml": build_postgres_project_toml(
            project_name="postgres_model_migrations", schema_name=schema_name, config=config
        )
        + _JANITOR_CONFIG
        + extra_config,
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
            f"    schema: {raw_schema_name}\n"
            "    table: raw_orders\n"
        ),
    }
    project_dir: Path = tmp_path / "postgres_model_migrations"
    models_dir: Path = project_dir / "sql" / "models"
    stale: Path
    for stale in models_dir.glob("*.sql"):
        stale.unlink()
    files.update({f"sql/models/{name}.sql": sql for name, sql in models.items()})
    return prepare_inline_project(
        tmp_path=tmp_path, project_name="postgres_model_migrations", repo_files=files
    )


def load_raw_orders(*, raw_schema_name: str, config: dict[str, object]) -> None:
    """Create five raw orders, one per January day, in the source schema."""

    execute_postgres_sql(sql=f"CREATE SCHEMA IF NOT EXISTS {raw_schema_name}", config=config)
    execute_postgres_sql(
        sql=(
            f"CREATE TABLE {raw_schema_name}.raw_orders AS SELECT i AS order_id, "
            "TIMESTAMP '2026-01-01' + (i - 1) * INTERVAL '1 day' AS order_date, "
            "100 + i AS amount_cents FROM generate_series(1, 5) AS t(i)"
        ),
        config=config,
    )


def create_unwritable_migration_table(*, schema_name: str, config: dict[str, object]) -> None:
    """Occupy the migration state name with a read-only view so the event insert fails."""

    columns: str = ", ".join(
        f"CAST(NULL AS TEXT) AS {column}" for column in _MIGRATION_TEXT_COLUMNS
    )
    execute_postgres_sql(
        sql=(
            f"CREATE VIEW {schema_name}._sqlbuild_migrations AS SELECT {columns}, "
            "CAST(NULL AS TIMESTAMP) AS created_at WHERE false"
        ),
        config=config,
    )


def archive_names(
    *, schema_name: str, kind: str, config: dict[str, object]
) -> tuple[tuple[object, ...], ...]:
    """Return every migration archive of one kind in the managed schema."""

    return fetch_postgres_rows(
        sql=(
            "SELECT table_name FROM information_schema.tables "
            f"WHERE table_schema = '{schema_name}' "
            "AND table_name LIKE '\\_sqb\\_archive\\_\\_%' "
            f"AND position('__{kind}__' IN table_name) > 0 ORDER BY 1"
        ),
        config=config,
    )


def ordered_ids(*, relation: str, config: dict[str, object]) -> tuple[tuple[object, ...], ...]:
    """Return the sorted order IDs readable through one relation."""

    return fetch_postgres_rows(sql=f"SELECT order_id FROM {relation} ORDER BY 1", config=config)


def create_external_dependent_views(
    *, raw_schema_name: str, schema_name: str, config: dict[str, object]
) -> None:
    """Create plain, security-option, and check-option views on the destination."""

    destination: str = f"{schema_name}.{DESTINATION_MODEL}"
    statements: tuple[str, ...] = (
        f"CREATE VIEW {raw_schema_name}.orders_dashboard AS SELECT order_id FROM {destination}",
        f"GRANT SELECT ON {raw_schema_name}.orders_dashboard TO PUBLIC",
        (
            f"CREATE VIEW {raw_schema_name}.orders_invoker "
            "WITH (security_barrier=true, security_invoker=true) AS "
            f"SELECT order_id FROM {destination}"
        ),
        (
            f"CREATE VIEW {raw_schema_name}.orders_checked AS "
            f"SELECT order_id, order_date, amount_cents FROM {destination} "
            "WHERE order_id > 0 WITH CASCADED CHECK OPTION"
        ),
    )
    statement: str
    for statement in statements:
        execute_postgres_sql(sql=statement, config=config)


def view_catalog(
    *, raw_schema_name: str, config: dict[str, object]
) -> tuple[tuple[object, ...], ...]:
    """Return (view, options, owner, privileges) for every view in the source schema."""

    return fetch_postgres_rows(
        sql=(
            "SELECT view.relname, coalesce(array_to_string(view.reloptions, ','), ''), "
            "pg_get_userbyid(view.relowner), coalesce(view.relacl::text, '') "
            "FROM pg_class AS view JOIN pg_namespace AS namespace "
            "ON namespace.oid = view.relnamespace "
            f"WHERE namespace.nspname = '{raw_schema_name}' AND view.relkind = 'v' ORDER BY 1"
        ),
        config=config,
    )


FACT_ORDERS_MODEL: str = "fct_orders"
_COLUMN_MIGRATION_TEXT_COLUMNS: tuple[str, ...] = (
    "event_id",
    "target_name",
    "model_name",
    "relation_database",
    "relation_schema",
    "relation_name",
    "origin_column",
    "destination_column",
    "discovery",
    "decision",
    "run_id",
)


def fact_orders_sql(*, amount: str = "amount_cents", columns: str = "") -> str:
    """Return an incremental orders fact model with an optional column migrations block."""

    declarations: str = {"": ""}.get(columns, f"  columns ({columns}),\n")
    return (
        "MODEL (description 'Test model.',\n"
        "  materialized incremental,\n"
        "  incremental_strategy delete_insert,\n"
        "  unique_key order_id,\n"
        "  cursor order_date,\n"
        "  cursor_type timestamp,\n"
        "  cursor_grain day,\n"
        '  cursor_start "2026-01-01",\n'
        "  replay_on_change full,\n"
        f"{declarations}"
        ");\n\n"
        f'SELECT order_id, order_date, {amount} FROM __source("raw_orders")\n'
    )


def fact_order_columns(
    *, schema_name: str, config: dict[str, object]
) -> tuple[tuple[object, ...], ...]:
    """Return the physical column names of the orders fact table in order."""

    return fetch_postgres_rows(
        sql=(
            "SELECT column_name FROM information_schema.columns "
            f"WHERE table_schema = '{schema_name}' AND table_name = '{FACT_ORDERS_MODEL}' "
            "ORDER BY ordinal_position"
        ),
        config=config,
    )


def create_unwritable_column_migration_table(
    *, schema_name: str, config: dict[str, object]
) -> None:
    """Occupy the column migration state name with a read-only view so the insert fails."""

    columns: str = ", ".join(
        f"CAST(NULL AS TEXT) AS {column}" for column in _COLUMN_MIGRATION_TEXT_COLUMNS
    )
    execute_postgres_sql(
        sql=(
            f"CREATE VIEW {schema_name}._sqlbuild_column_migrations AS SELECT {columns}, "
            "CAST(NULL AS TIMESTAMP) AS created_at WHERE false"
        ),
        config=config,
    )


_OLD_NAME_HEADERS: dict[str, str] = {
    "table": "  materialized table,\n",
    "view": "  materialized view,\n",
    "incremental": (
        "  materialized incremental,\n"
        "  incremental_strategy delete_insert,\n"
        "  unique_key order_id,\n"
        "  cursor order_date,\n"
        "  cursor_type timestamp,\n"
        "  cursor_grain day,\n"
        '  cursor_start "2026-01-01",\n'
    ),
    "incremental_sync": (
        "  materialized incremental,\n"
        "  incremental_strategy delete_insert,\n"
        "  unique_key order_id,\n"
        "  cursor order_date,\n"
        "  cursor_type timestamp,\n"
        "  cursor_grain day,\n"
        '  cursor_start "2026-01-01",\n'
        "  on_schema_change sync_all_columns,\n"
    ),
}


def old_name_model_sql(
    *,
    materialized: str,
    migrate_from: str = "",
    columns: str = "order_id, order_date, amount_cents",
    migrate_force: bool = False,
) -> str:
    """Return a table or incremental orders model with an optional migrate_from header."""

    migration: str = {"": ""}.get(migrate_from, f"  migrate_from {migrate_from},\n")
    migration += {False: "", True: "  migrate_force true,\n"}[migrate_force]
    return (
        f"MODEL (description 'Test model.',\n{_OLD_NAME_HEADERS[materialized]}{migration});\n\n"
        f'SELECT {columns} FROM __source("raw_orders")\n'
    )


def build_ok(project_dir: Path) -> subprocess.CompletedProcess[str]:
    """Run sqb build and require success."""

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert result.returncode == 0, result.stdout + result.stderr
    return result


def _crash(connection: Any) -> None:
    """Die like a killed process: the session ends, so nothing after this point runs or commits."""

    connection.close()
    raise RuntimeError("simulated crash")


def _crashing_execute(
    monkeypatch: pytest.MonkeyPatch, *, crashes_at: Callable[[str, list[str]], bool]
) -> None:
    original: Callable[..., Any] = PostgresAdapter.execute
    executed: list[str] = []

    def crash(self: PostgresAdapter, *, connection: Any, sql: str) -> Any:
        del self, sql
        _crash(connection)

    outcomes: dict[bool, Callable[..., Any]] = {True: crash, False: original}

    def execute(self: PostgresAdapter, *, connection: Any, sql: str) -> Any:
        executed.append(sql)
        return outcomes[crashes_at(sql, executed)](self, connection=connection, sql=sql)

    monkeypatch.setattr(PostgresAdapter, "execute", execute)


def _is_second_swap_rename(sql: str, executed: list[str]) -> bool:
    swap_renames: list[str] = [*filter(lambda statement: "__swap_staging" in statement, executed)]
    return swap_renames[1:2] == [sql]


def _is_compatibility_view_rebind(sql: str, executed: list[str]) -> bool:
    del executed
    target: str = sql.split(" AS ")[0].replace('"', "")
    return target.startswith("CREATE OR REPLACE VIEW") and target.endswith(".revenue")


def _is_displaced_drop(sql: str, executed: list[str]) -> bool:
    del executed
    return sql.startswith("DROP TABLE") and "__staging" in sql


def _is_column_drop(sql: str, executed: list[str]) -> bool:
    del executed
    return "DROP COLUMN" in sql


def fail_mid_swap(monkeypatch: pytest.MonkeyPatch) -> None:
    """Crash on the second rename of a swap, after the new relation already holds the name."""

    _crashing_execute(monkeypatch, crashes_at=_is_second_swap_rename)


def fail_bound_view_rebind(monkeypatch: pytest.MonkeyPatch) -> None:
    """Crash while the compatibility view is being pointed at the new relation."""

    _crashing_execute(monkeypatch, crashes_at=_is_compatibility_view_rebind)


def fail_displaced_drop(monkeypatch: pytest.MonkeyPatch) -> None:
    """Crash after compatibility views follow the new relation, before the old one is dropped."""

    _crashing_execute(monkeypatch, crashes_at=_is_displaced_drop)


def fail_column_drop(monkeypatch: pytest.MonkeyPatch) -> None:
    """Crash on the column drop of an incremental schema change."""

    _crashing_execute(monkeypatch, crashes_at=_is_column_drop)


def no_postgres_failure(monkeypatch: pytest.MonkeyPatch) -> None:
    """Install nothing."""

    del monkeypatch


def build_in_process(*, project_dir: Path, capsys: pytest.CaptureFixture[str]) -> int:
    """Run sqb build in-process so faults can be injected, returning its exit code."""

    from sqlbuild._native import run_cli as main

    _ = capsys.readouterr()
    exit_code: int = main(["--project-dir", str(project_dir), "--no-color", "build"])
    output: str = "".join(capsys.readouterr())
    assert exit_code in (0, 1), output
    return exit_code


def reader_rows(
    *, config: dict[str, object], role: str, sql: str
) -> tuple[tuple[object, ...], ...]:
    """Run one query as a login role that holds only the privileges granted to it."""

    reader: dict[str, object] = {**config, "user": role, "password": role}
    return fetch_postgres_rows(sql=sql, config=reader)


def reader_error(*, config: dict[str, object], role: str, sql: str) -> str:
    """Return the error a login role gets for one query, or an empty string."""

    try:
        _ = reader_rows(config=config, role=role, sql=sql)
    except Exception as error:
        return str(error).splitlines()[0]
    return ""


def create_login_role(*, role: str, config: dict[str, object]) -> None:
    """Create a login role whose password is its name, unless it exists."""

    execute_postgres_sql(
        sql=(
            f"DO $$ BEGIN CREATE ROLE {role} LOGIN PASSWORD '{role}'; "
            "EXCEPTION WHEN duplicate_object THEN NULL; END $$"
        ),
        config=config,
    )


def replace_view(*, view: str, sql: str, config: dict[str, object]) -> None:
    """Replace a view with one defined by ``sql``; an empty ``sql`` leaves it alone."""

    statements: dict[bool, tuple[str, ...]] = {
        True: (),
        False: (f"DROP VIEW {view}", f"CREATE VIEW {view} AS {sql}"),
    }
    statement: str
    for statement in statements[not sql]:
        execute_postgres_sql(sql=statement, config=config)


def revoke_view_select(*, view: str, role: str, revoke: bool, config: dict[str, object]) -> None:
    """Revoke a role's SELECT on a view when ``revoke`` is set."""

    statements: dict[bool, tuple[str, ...]] = {
        True: (f"REVOKE SELECT ON {view} FROM {role}",),
        False: (),
    }
    statement: str
    for statement in statements[revoke]:
        execute_postgres_sql(sql=statement, config=config)


def build_long_model_name_project_files(
    *, project_toml: str, schema_name: str, model_name: str, model_columns: str
) -> dict[str, str]:
    """Build a contracted table model whose name nearly fills the identifier limit."""

    return {
        "sqlbuild_project.toml": project_toml + 'contract = "enforced"\n',
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_orders\n"
            "    description: Raw orders.\n"
            f"    schema: {schema_name}\n"
            "    table: raw_orders\n"
            "    columns:\n"
            "      - name: id\n"
            "        type: INTEGER\n"
            "      - name: amount\n"
            "        type: INTEGER\n"
        ),
        f"sql/models/{model_name}.sql": (
            "MODEL (\n"
            "  description 'Order totals for a long-named model.',\n"
            "  materialized table,\n"
            "  sql_analysis false,\n"
            f"  columns (\n{model_columns}  ),\n"
            ");\n\n"
            "SELECT CAST(SUM(amount) AS BIGINT) AS total_amount\n"
            'FROM __source("raw_orders")\n'
        ),
        "tests/scenarios/long_name_totals.sql": (
            "SCENARIO (description 'Totals for a long-named model.');\n\n"
            "WITH\n"
            "__source__raw_orders AS (\n"
            "  SELECT 1 AS id, 10 AS amount\n"
            "),\n"
            f"__expected__{model_name} AS (\n"
            "  SELECT 10 AS total_amount\n"
            ")\n"
            "SELECT 1\n"
        ),
    }


def postgres_relation_names(
    *, schema_name: str, name_prefix: str, config: dict[str, object]
) -> tuple[str, ...]:
    """Return the relation names in one Postgres schema that start with a literal prefix."""

    return tuple(
        str(row[0])
        for row in fetch_postgres_rows(
            sql=(
                "SELECT table_name FROM information_schema.tables "
                f"WHERE table_schema = '{schema_name}' "
                f"AND starts_with(table_name, '{name_prefix}') ORDER BY table_name"
            ),
            config=config,
        )
    )


def postgres_table_schemas(*, name: str, config: dict[str, object]) -> set[str]:
    """The schemas holding a table called `name`."""

    rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=f"SELECT table_schema FROM information_schema.tables WHERE table_name = '{name}'",
        config=config,
    )
    return {str(row[0]) for row in rows}


def prepare_postgres_preserve_project(
    *,
    tmp_path: Path,
    config: dict[str, object],
    target_lines: str,
    model_schema: str,
    adapter_source: str,
) -> Path:
    """An inline Postgres project with a `preserve` target and a cost-recording adapter."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="postgres_preserve_own_tables",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "postgres_preserve_own_tables"\nadapter = "postgres_costs"\n'
                'default_target = "live"\n\n[connection]\n'
                f'host = "{config["host"]}"\nport = {config["port"]}\n'
                f'dbname = "{config["dbname"]}"\nuser = "{config["user"]}"\n'
                f'password = "{config["password"]}"\n\n'
                f'[targets.live]\nschema = "preserve"\n{target_lines}\n'
                f'[defaults]\nmaterialized = "table"\nschema = "{model_schema}"\n\n'
                "[rules]\nselect = []\n"
            ),
            "sql/models/orders.sql": (
                'MODEL (description "Orders.");\n\n'
                "SELECT 1 AS order_id, 100 AS amount_cents\n"
                "UNION ALL\nSELECT 2 AS order_id, 200 AS amount_cents\n"
            ),
            "python/adapters/postgres_costs.py": adapter_source,
        },
    )


_SQLLOAD_LOADER: str = """from sqlbuild.loaders import loader


@loader(write_strategy="append", state="logged")
def raw_events(ctx):
    '''Events SQLLoad writes.'''
    return [{"event_id": 1, "event_kind": "click"}, {"event_id": 2, "event_kind": "view"}]
"""

_SELF_MANAGED_LOADER: str = """from sqlbuild.loaders import loader


@loader()
def raw_notes(ctx):
    '''Notes the loader writes itself.'''
    ctx.execute_sql(f"DROP TABLE IF EXISTS {ctx.destination}")
    ctx.execute_sql(f"CREATE TABLE {ctx.destination} AS SELECT 1 AS note_id")
"""


def build_loader_roles_project_files(
    *,
    schemas: tuple[str, str],
    config: dict[str, object],
    roles: tuple[str, str],
    loader_connection: str,
    landing: Path,
    loader_keys: str = "",
) -> dict[str, str]:
    """A Postgres project building into `schemas[0]` as `roles[1]` and loading into `schemas[1]`:
    a SQLLoad loader, a self-managed loader, a files load from `landing` and a model reading
    the loaders; the loader's connection also sets `loader_keys`."""

    loader, transformer = roles

    def connection(user: str) -> str:
        return (
            f'host = "{config["host"]}"\nport = {config["port"]}\n'
            f'dbname = "{config["dbname"]}"\nuser = "{user}"\npassword = "secret"\n'
        )

    return {
        "sqlbuild_project.toml": (
            'name = "loader_roles"\nadapter = "postgres"\ndefault_target = "dev"\n'
            'extra_paths = ["landing"]\n\n'
            f"[connections.transformer]\n{connection(transformer)}\n"
            f"[connections.loader]\n{connection(loader)}{loader_keys}\n"
            f'[connections.landing]\nkind = "filesystem"\nroot = "{landing.as_posix()}"\n\n'
            f'[targets.dev]\nconnection = "transformer"\n{loader_connection}'
            f'schema = "{schemas[0]}"\nloader_schema = "{schemas[1]}"\n\n'
            '[defaults]\nmaterialized = "table"\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_events\n    description: Events.\n    managed: true\n"
            "    columns:\n      - name: event_id\n        type: BIGINT\n"
            "  - name: raw_notes\n    description: Notes.\n    managed: true\n"
        ),
        "sql/sources/shop.yml": (
            "load:\n  name: shop\n  kind: files\n  connection: landing\n"
            "  path: orders/\n  format: csv\n  table_name: shop__orders\n"
            "  write_strategy: replace\n"
            "sources:\n  - name: shop__orders\n    description: Orders.\n"
            "    columns:\n      - name: id\n        type: BIGINT\n"
        ),
        "landing/orders/orders.csv": "id\n1\n",
        "python/nodes/loaders/__init__.py": (
            "from .raw_events.loader import raw_events\nfrom .raw_notes.loader import raw_notes\n"
        ),
        "python/nodes/loaders/raw_events/loader.py": _SQLLOAD_LOADER,
        "python/nodes/loaders/raw_notes/loader.py": _SELF_MANAGED_LOADER,
        "sql/models/standalone.sql": (
            "MODEL (description 'A model reading no load.', materialized table);\n\n"
            "SELECT 1 AS id\n"
        ),
        "sql/models/event_notes.sql": (
            "MODEL (description 'Events with notes.', materialized table);\n\n"
            'SELECT e.event_id, n.note_id FROM __source("raw_events") e '
            'CROSS JOIN __source("raw_notes") n\n'
        ),
    }


def postgres_table_owners(
    *, schemas: tuple[str, ...], config: dict[str, object], pattern: str = "%"
) -> dict[str, str]:
    """The owner of each table in `schemas` whose name is `LIKE pattern`."""

    listed: str = ", ".join(repr(schema) for schema in schemas)
    return {
        str(name): str(owner)
        for name, owner in fetch_postgres_rows(
            config=config,
            sql=(
                "SELECT tablename, tableowner FROM pg_tables WHERE schemaname IN "
                f"({listed}) AND tablename LIKE '{pattern}'"
            ),
        )
    }


def create_loader_roles_warehouse(
    *,
    schemas: tuple[str, str],
    config: dict[str, object],
    roles: tuple[str, str],
    setup: tuple[str, str],
) -> None:
    """Roles `roles` (loader, transformer) that may create schemas, the transformer's build schema
    `schemas[0]`, then `setup`'s SQL run as the loader with `{raw}` naming `schemas[1]` and as the
    admin with `{raw}`, `{loader}`, `{transformer}` and `{dbname}`; the transformer can read what
    the loader creates."""

    loader, transformer = roles
    loader_setup, admin_setup = setup
    execute_postgres_sql(
        config=config,
        sql=(
            f"CREATE ROLE {loader} LOGIN PASSWORD 'secret'; "
            f"CREATE ROLE {transformer} LOGIN PASSWORD 'secret'; "
            f"GRANT CREATE ON DATABASE {config['dbname']} TO {loader}, {transformer}; "
            f"CREATE SCHEMA {schemas[0]} AUTHORIZATION {transformer}; "
            f"ALTER DEFAULT PRIVILEGES FOR ROLE {loader} GRANT USAGE ON SCHEMAS TO {transformer}; "
            f"ALTER DEFAULT PRIVILEGES FOR ROLE {loader} GRANT SELECT ON TABLES TO {transformer}; "
            f"SET ROLE {loader}; {loader_setup.format(raw=schemas[1])} RESET ROLE; "
            + admin_setup.format(
                raw=schemas[1], loader=loader, transformer=transformer, dbname=config["dbname"]
            )
        ),
    )


def drop_loader_roles_warehouse(
    *, schemas: tuple[str, str], config: dict[str, object], roles: tuple[str, str]
) -> None:
    """Drop `schemas` and the roles `create_loader_roles_warehouse` made."""

    loader, transformer = roles
    execute_postgres_sql(
        config=config,
        sql=(
            f"DROP SCHEMA IF EXISTS {schemas[0]}, {schemas[1]} CASCADE; "
            f"DROP OWNED BY {loader}; DROP OWNED BY {transformer}; "
            f"DROP ROLE IF EXISTS {loader}; DROP ROLE IF EXISTS {transformer}"
        ),
    )


def commented_postgres_view_sql(columns: str) -> str:
    """A view of one `id` column whose header declares `columns`."""

    return f'MODEL (description "It\'s a view.", materialized view{columns});\n\nSELECT 1 AS id\n'


def commented_postgres_incremental_sql(description: str) -> str:
    """An incremental model over `orders_raw` whose mixed-case `Amount` column is described."""

    return (
        f'MODEL (description "{description}",\n'
        "  materialized incremental,\n"
        "  incremental_strategy append,\n"
        "  cursor order_id,\n"
        "  cursor_type integer,\n"
        "  cursor_inputs (orders_raw order_id),\n"
        '  columns (Amount (description "Amount in cents.")),\n'
        ");\n\n"
        'SELECT order_id, Amount, note FROM __ref("orders_raw")\n'
    )


def postgres_relation_comments(*, schema_name: str, config: dict[str, object]) -> dict[str, object]:
    """Each commented relation and `relation.column` in `schema_name`, with its comment."""

    rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=(
            "SELECT concat_ws('.', c.relname, a.attname), d.description FROM pg_description d"
            " JOIN pg_class c ON c.oid = d.objoid"
            " JOIN pg_namespace n ON n.oid = c.relnamespace"
            " LEFT JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = d.objsubid"
            f" WHERE n.nspname = '{schema_name}' AND c.relname NOT LIKE '\\_%'"
        ),
        config=config,
    )
    return {str(row[0]): row[1] for row in rows}


def postgres_table_access(
    *, schema_name: str, name: str, config: dict[str, object]
) -> tuple[str, tuple[tuple[object, ...], ...]]:
    """A table's owner and its other grants as (privilege, grantee, column) rows."""

    relation: str = (
        "FROM pg_class AS relation "
        "JOIN pg_namespace AS namespace ON namespace.oid = relation.relnamespace "
    )
    grantee: str = "CASE WHEN acl.grantee = 0 THEN 'PUBLIC' ELSE pg_get_userbyid(acl.grantee) END"
    where: str = (
        f"WHERE namespace.nspname = '{schema_name}' AND relation.relname = '{name}' "
        "AND acl.grantee <> relation.relowner"
    )
    owner: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=f"SELECT tableowner FROM pg_tables WHERE schemaname = '{schema_name}' "
        f"AND tablename = '{name}'",
        config=config,
    )
    grants: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=(
            f"SELECT acl.privilege_type, {grantee}, '' {relation}"
            f"CROSS JOIN LATERAL aclexplode(relation.relacl) AS acl {where} "
            f"UNION ALL SELECT acl.privilege_type, {grantee}, attribute.attname {relation}"
            "JOIN pg_attribute AS attribute ON attribute.attrelid = relation.oid "
            f"CROSS JOIN LATERAL aclexplode(attribute.attacl) AS acl {where} "
            "ORDER BY 1, 2, 3"
        ),
        config=config,
    )
    return str(owner[0][0]), grants


def role_schema(*, login: str, role: str, config: dict[str, object]) -> str:
    """A fresh schema owned by `role`, a NOLOGIN role granted to the login role `login`."""

    schema: str = build_unique_schema_name(prefix="role")
    create_login_role(role=login, config=config)
    execute_postgres_sql(
        sql=(
            f'DO $$ BEGIN CREATE ROLE "{role}" NOLOGIN; '
            "EXCEPTION WHEN duplicate_object THEN NULL; END $$; "
            f'GRANT "{role}" TO {login}; '
            f'CREATE SCHEMA {schema} AUTHORIZATION "{role}"'
        ),
        config=config,
    )
    return schema


def cancel_role_run(
    *, login: dict[str, object], config: dict[str, object], role: str, run_id: str
) -> tuple[bool, int, tuple[str, ...]]:
    """Whether cancelling run `run_id` through `config` stopped a sleep it ran as `role`.

    The sleep signs in as `login` and acts as `role`; the result is whether the cancel was
    confirmed, how many statements it cancelled, and how the sleep ended.
    """

    import threading
    import time

    import psycopg
    from psycopg import sql
    from psycopg.conninfo import make_conninfo

    from sqlbuild.adapter.contract.models import RunStatementsCancellation

    outcome: list[str] = []
    keys: dict[str, Any] = dict(login)

    def sleep() -> None:
        conninfo: str = make_conninfo(**keys, application_name=f"sqlbuild-{run_id}")
        with psycopg.connect(conninfo, autocommit=True) as connection:
            connection.execute(sql.SQL("SET ROLE {}").format(sql.Identifier(role)))
            try:
                connection.execute("SELECT pg_sleep(60)")
                outcome.append("finished")
            except psycopg.errors.QueryCanceled:
                outcome.append("cancelled")

    sleeper: threading.Thread = threading.Thread(target=sleep)
    sleeper.start()
    time.sleep(2)
    adapter: PostgresAdapter = PostgresAdapter()
    connection: Any = adapter.connect(dict(config))
    try:
        result: RunStatementsCancellation = adapter.cancel_run_statements(
            connection=connection, run_id=run_id, principal=None, untagged_statements=0
        )
    finally:
        adapter.close(connection)
    sleeper.join(timeout=30)
    return result.confirmed, result.cancelled, tuple(outcome)


def sink_role_project(
    *,
    tmp_path: Path,
    config: dict[str, object],
    place: tuple[str, str],
    grants: str,
    models: tuple[str, str, Mapping[str, str]],
) -> Path:
    """A sink built once as the admin from the first SQL, then run as `role` with `grants`."""

    schema, role = place
    first, second, others = models
    keys: str = f'loader_schema = "{schema}"\n'
    destination: dict[str, object] = {"kind": "postgres", **config}
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path, destination=destination, sink_keys=keys, model_sql=first
    )
    for name, sql in others.items():
        (project_dir / "sql" / "models" / name).write_text(sql, encoding="utf-8")
    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert built.returncode == 0, built.stdout + built.stderr
    execute_postgres_sql(
        sql=(
            f"CREATE ROLE {role} LOGIN PASSWORD '{role}'; "
            f"GRANT USAGE ON SCHEMA {schema} TO {role}; {grants}"
        ),
        config=config,
    )
    return sink_delivery_project(
        tmp_path=tmp_path,
        destination={**destination, "user": role, "password": role},
        sink_keys=keys,
        model_sql=second,
    )


def deliver_into_exported_table(
    *,
    tmp_path: Path,
    config: dict[str, object],
    schema: str,
    model_sql: str,
    exporter: tuple[str, tuple[str, ...]],
) -> PostgresExportedDelivery:
    """`sqb` run with `exporter`'s command into an exporter's `orders` that a BI role reads."""

    bi: str = f"bi_{uuid.uuid4().hex[:8]}"
    oid: str = f"SELECT '{schema}.orders'::regclass::oid"
    execute_postgres_sql(
        sql=(
            f"CREATE SCHEMA {schema}; "
            f"CREATE TABLE {schema}.orders ({exporter[0]}, note TEXT DEFAULT 'exported'); "
            f"INSERT INTO {schema}.orders (order_id) VALUES (7); "
            f"CREATE ROLE {bi} NOLOGIN; GRANT USAGE ON SCHEMA {schema} TO {bi}; "
            f"GRANT SELECT ON {schema}.orders TO {bi}"
        ),
        config=config,
    )
    try:
        exported: tuple[tuple[object, ...], ...] = fetch_postgres_rows(sql=oid, config=config)
        project_dir: Path = sink_delivery_project(
            tmp_path=tmp_path,
            destination={"kind": "postgres", **config},
            sink_keys=f'loader_schema = "{schema}"\n',
            model_sql=model_sql,
        )
        run: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", *exporter[1]), project_dir=project_dir
        )
        delivery: PostgresExportedDelivery = PostgresExportedDelivery(
            output=" ".join((run.stdout + run.stderr).split()),
            exit_code=run.returncode,
            rows=fetch_postgres_rows(
                sql=f"SELECT order_id FROM {schema}.orders ORDER BY order_id", config=config
            ),
            metadata_columns=fetch_postgres_rows(
                sql=(
                    "SELECT column_name FROM information_schema.columns "
                    f"WHERE table_schema = '{schema}' AND table_name = 'orders' "
                    "AND starts_with(column_name, '_sqlload_') ORDER BY column_name"
                ),
                config=config,
            ),
            bi_reads=fetch_postgres_rows(
                sql=f"SELECT has_table_privilege('{bi}', '{schema}.orders', 'SELECT')",
                config=config,
            )
            == ((True,),),
            same_table=fetch_postgres_rows(sql=oid, config=config) == exported,
        )
    finally:
        execute_postgres_sql(sql=f"DROP OWNED BY {bi}; DROP ROLE {bi}", config=config)
    return delivery


_BLOCKED_WAIT_SECONDS: float = 120.0
_INTERRUPTED_BUILD_SECONDS: float = 120.0
_SINK_MODEL: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders, write_strategy append)),\n);\n\n"
    "SELECT range AS order_id FROM range(3)\n"
)


def prepare_delivered_sink_project(
    *, tmp_path: Path, config: dict[str, object], schema: str
) -> Path:
    """A DuckDB project whose model's sink has delivered its 3 rows into `schema`.orders once."""

    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "postgres", **config},
        sink_keys=f'loader_schema = "{schema}"\n',
        model_sql=_SINK_MODEL,
    )
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    return project_dir


def prepare_postgres_source_load_project(
    *, tmp_path: Path, config: dict[str, object], schema: str
) -> Path:
    """A DuckDB project whose `load:` appends `schema`.orders, 1,000 rows in Postgres, to DuckDB."""

    execute_postgres_sql(
        sql=f"CREATE SCHEMA {schema}; "
        f"CREATE TABLE {schema}.orders AS SELECT g AS id FROM generate_series(1, 1000) AS g",
        config=config,
    )
    connection: str = "".join(f"{key} = {json.dumps(value)}\n" for key, value in config.items())
    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="load_interrupt",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "load_interrupt"\nadapter = "duckdb"\ndefault_target = "prod"\n\n'
                f'[connections.shop_db]\nkind = "postgres"\n{connection}\n'
                '[connections.local]\nkind = "duckdb"\ndatabase = "shop.duckdb"\n\n'
                '[targets.prod]\nconnection = "local"\nschema = "prod"\n'
            ),
            "sql/sources/shop.yml": (
                "load:\n  name: shop\n  kind: postgres\n  connection: shop_db\n"
                f"  include: [{schema}.orders]\n  write_strategy: append\n"
                "sources:\n  - name: shop__orders\n    description: Orders from the shop database\n"
            ),
        },
    )


def postgres_sink_rows(*, project_dir: Path, config: dict[str, object], schema: str) -> int:
    """How many rows the sink table `schema`.orders holds."""

    rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=f"SELECT count(*) FROM {schema}.orders", config=config
    )
    return int(str(rows[0][0]))


def duckdb_loaded_tables(
    *, project_dir: Path, config: dict[str, object], schema: str
) -> tuple[str, ...]:
    """The load's table in DuckDB, prod.shop__orders, when the load created it."""

    with duckdb.connect(str(project_dir / "shop.duckdb"), read_only=True) as connection:
        rows: list[tuple[str]] = connection.execute(
            "SELECT table_name FROM duckdb_tables() "
            "WHERE schema_name = 'prod' AND table_name = 'shop__orders'"
        ).fetchall()
        return tuple(name for (name,) in rows)


def interrupt_build_waiting_on_lock(
    *, project_dir: Path, config: dict[str, object], table: str, release_after_seconds: float
) -> InterruptedLockedBuild:
    """Send `sqb build` SIGINT once a statement of it waits on `table`, which another session holds
    `ACCESS EXCLUSIVE` until `release_after_seconds` after the interrupt or the build ends."""

    adapter: PostgresAdapter = PostgresAdapter()
    locker: Any = adapter.connect(config)
    try:
        adapter.execute(connection=locker, sql="BEGIN")
        adapter.execute(connection=locker, sql=f"LOCK TABLE {table} IN ACCESS EXCLUSIVE MODE")
        locker_pid: object = adapter.execute(
            connection=locker, sql="SELECT pg_backend_pid()"
        ).fetchall()[0][0]
        process: subprocess.Popen[str] = subprocess.Popen(
            [
                str(Path(sys.executable).with_name("sqb")),
                "--no-color",
                "--project-dir",
                str(project_dir),
                "build",
            ],
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        release: threading.Timer = threading.Timer(
            release_after_seconds,
            adapter.execute,
            kwargs={"connection": locker, "sql": "ROLLBACK"},
        )
        try:
            _wait_until_blocked(process=process, config=config, locker_pid=locker_pid)
            sigint_ignored: bool = _ignores_sigint(pid=process.pid)
            interrupted_at: float = time.monotonic()
            process.send_signal(signal.SIGINT)
            release.start()
            output, _ = process.communicate(timeout=_INTERRUPTED_BUILD_SECONDS)
            stop_seconds: float = time.monotonic() - interrupted_at
        finally:
            release.cancel()
            process.kill()
    finally:
        adapter.close(locker)
    return InterruptedLockedBuild(
        sigint_ignored=sigint_ignored,
        returncode=process.returncode,
        stop_seconds=stop_seconds,
        output=output,
    )


def _wait_until_blocked(
    *, process: subprocess.Popen[str], config: dict[str, object], locker_pid: object
) -> None:
    deadline: float = time.monotonic() + _BLOCKED_WAIT_SECONDS
    blocked_sql: str = (
        f"SELECT count(*) FROM pg_stat_activity WHERE {locker_pid} = ANY(pg_blocking_pids(pid))"
    )
    while fetch_postgres_rows(sql=blocked_sql, config=config)[0][0] == 0:
        assert process.poll() is None, process.communicate()[0]
        assert time.monotonic() < deadline, "the build never waited on the lock"
        time.sleep(0.2)


def _ignores_sigint(*, pid: int) -> bool:
    status: str = Path(f"/proc/{pid}/status").read_text()
    ignored: re.Match[str] | None = re.search(r"^SigIgn:\s*([0-9a-f]+)$", status, re.MULTILINE)
    assert ignored is not None, status
    return bool(int(ignored.group(1), 16) & (1 << (signal.SIGINT - 1)))
