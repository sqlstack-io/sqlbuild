"""PostgreSQL e2e: views over a rebuilt table read the table that replaces it."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresPreviousTableViewE2ETestCase,
    PostgresRebuiltTableViewsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_ok,
    build_unique_schema_name,
    cleanup_postgres_schema,
    execute_postgres_sql,
    fetch_postgres_rows,
    load_raw_orders,
    ordered_ids,
    write_migration_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

_SIX_IDS: tuple[tuple[object, ...], ...] = ((1,), (2,), (3,), (4,), (5,), (6,))
_MICROBATCH_ORDERS: str = (
    "MODEL (description 'Orders.', materialized incremental,\n"
    "  incremental_strategy delete_insert, incremental_mode microbatch,\n"
    "  microbatch_strategy watermark, cursor_watermark_mode all, cursor order_date,\n"
    "  cursor_type timestamp, cursor_grain day, cursor_start '2026-01-01',\n"
    "  cursor_inputs (raw_orders (column order_date, roles [filter, watermark])),\n"
    "  batch_size 1d);\n\n"
    'SELECT order_id, order_date, amount_cents FROM __source("raw_orders")\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRebuiltTableViewsE2ETestCase(
            description="a table rebuild swaps the table in under its views",
            model_sql=(
                "MODEL (description 'Orders.', materialized table);\n\n"
                'SELECT order_id, amount_cents FROM __source("raw_orders")\n'
            ),
            rebuild_command=("--no-color", "build"),
            expected_ids=_SIX_IDS,
        ),
        PostgresRebuiltTableViewsE2ETestCase(
            description="a microbatch full refresh moves the old table aside under its views",
            model_sql=_MICROBATCH_ORDERS,
            rebuild_command=("--no-color", "build", "--full-refresh"),
            expected_ids=_SIX_IDS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_views_over_a_model_when_rebuilding_it_twice_on_postgres_then_views_read_new_rows(
    tmp_path: Path,
    test_case: PostgresRebuiltTableViewsE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    """A view bound to the old table would block its drop or keep reading the old rows."""

    schema_name: str = build_unique_schema_name(prefix="sqlbuild_rebuilt_views")
    raw_schema_name: str = f"{schema_name}_raw"
    load_raw_orders(raw_schema_name=raw_schema_name, config=postgres_e2e_config)
    try:
        project_dir: Path = write_migration_project(
            tmp_path=tmp_path,
            schema_name=schema_name,
            raw_schema_name=raw_schema_name,
            config=postgres_e2e_config,
            models={
                "orders": test_case.model_sql,
                "order_ids": (
                    "MODEL (description 'Order ids.', materialized view);\n\n"
                    'SELECT o.order_id FROM __ref("orders") AS o\n'
                ),
            },
        )
        _ = build_ok(project_dir)
        execute_postgres_sql(
            sql=(
                f"CREATE VIEW {raw_schema_name}.order_report WITH (security_barrier=true) AS "
                f"SELECT order_id FROM {schema_name}.orders"
            ),
            config=postgres_e2e_config,
        )
        execute_postgres_sql(
            sql=f"INSERT INTO {raw_schema_name}.raw_orders VALUES (6, TIMESTAMP '2026-01-06', 206)",
            config=postgres_e2e_config,
        )

        rebuilds: tuple[subprocess.CompletedProcess[str], ...] = tuple(
            run_sqb(command=test_case.rebuild_command, project_dir=project_dir) for _ in range(2)
        )

        for rebuild in rebuilds:
            assert rebuild.returncode == 0, rebuild.stdout + rebuild.stderr
        for relation in (f"{schema_name}.order_ids", f"{raw_schema_name}.order_report"):
            assert ordered_ids(relation=relation, config=postgres_e2e_config) == (
                test_case.expected_ids
            ), relation
        assert fetch_postgres_rows(
            sql=(
                "SELECT array_to_string(reloptions, ',') FROM pg_class "
                f"WHERE oid = '{raw_schema_name}.order_report'::regclass"
            ),
            config=postgres_e2e_config,
        ) == (("security_barrier=true",),)
    finally:
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)
        cleanup_postgres_schema(schema_name=raw_schema_name, config=postgres_e2e_config)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresPreviousTableViewE2ETestCase(
            description="a view on the moved-aside table blocks its drop and is named",
            expected_exit_code=1,
            expected_fragments=(
                "{stale} still read {schema}.__sqb_prev__orders",
                "re-create {stale} to read {schema}.orders",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_view_reading_the_previous_table_when_full_refreshing_then_the_error_names_it(
    test_case: PostgresPreviousTableViewE2ETestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:

    schema_name: str = build_unique_schema_name(prefix="sqlbuild_previous_views")
    raw_schema_name: str = f"{schema_name}_raw"
    load_raw_orders(raw_schema_name=raw_schema_name, config=postgres_e2e_config)
    stale: str = f"{raw_schema_name}.order_report"
    try:
        project_dir: Path = write_migration_project(
            tmp_path=tmp_path,
            schema_name=schema_name,
            raw_schema_name=raw_schema_name,
            config=postgres_e2e_config,
            models={"orders": _MICROBATCH_ORDERS},
        )
        _ = build_ok(project_dir)
        refresh: tuple[str, ...] = ("--no-color", "build", "--full-refresh")
        first: subprocess.CompletedProcess[str] = run_sqb(command=refresh, project_dir=project_dir)
        execute_postgres_sql(
            sql=f"CREATE VIEW {stale} AS SELECT order_id FROM {schema_name}.__sqb_prev__orders",
            config=postgres_e2e_config,
        )

        refused: subprocess.CompletedProcess[str] = run_sqb(
            command=refresh, project_dir=project_dir
        )

        assert first.returncode == 0, first.stdout + first.stderr
        output: str = " ".join((refused.stdout + refused.stderr).split())
        assert refused.returncode == test_case.expected_exit_code, output
        assert all(
            fragment.format(stale=stale, schema=schema_name) in output
            for fragment in test_case.expected_fragments
        ), output
    finally:
        execute_postgres_sql(sql=f"DROP VIEW IF EXISTS {stale}", config=postgres_e2e_config)
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)
        cleanup_postgres_schema(schema_name=raw_schema_name, config=postgres_e2e_config)
