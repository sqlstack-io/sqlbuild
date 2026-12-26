"""PostgreSQL e2e: models named after reserved words or quoted names build like any other."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresCaseCollisionE2ETestCase,
    PostgresReservedWordModelsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_ok,
    build_unique_schema_name,
    cleanup_postgres_schema,
    execute_postgres_sql,
    fetch_postgres_rows,
    load_raw_orders,
    write_migration_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresReservedWordModelsE2ETestCase(
            description="a table, a view over a merge incremental and a table over both rebuild",
            models={
                "inner": (
                    "MODEL (description 'Orders over 102 cents.', materialized table);\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders") '
                    "WHERE amount_cents > 102\n"
                ),
                "order": (
                    "MODEL (description 'Ids of orders over 102 cents.', materialized view);\n\n"
                    'SELECT s.order_id FROM __ref("select") AS s WHERE s.amount_cents > 102\n'
                ),
                "select": (
                    "MODEL (description 'Orders merged by id.', materialized incremental,\n"
                    "  incremental_strategy merge, unique_key [order_id]);\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders")\n'
                ),
                "table": (
                    "MODEL (description 'Orders over 102 cents replaced by id.',\n"
                    "  materialized incremental, incremental_strategy delete_insert,\n"
                    "  unique_key [order_id]);\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders") '
                    "WHERE amount_cents > 102\n"
                ),
                "order_totals": (
                    "MODEL (description 'Each order with its amount.', materialized table);\n\n"
                    'SELECT d.order_id, i.amount_cents FROM __ref("order") AS d\n'
                    'JOIN __ref("inner") AS i ON i.order_id = d.order_id\n'
                ),
            },
            expected_rows={
                '"inner"': ((3, 103), (4, 104), (5, 105), (6, 206)),
                '"order"': ((3,), (4,), (5,), (6,)),
                '"select"': ((1, 101), (2, 102), (3, 103), (4, 104), (5, 105), (6, 206)),
                '"table"': ((3, 103), (4, 104), (5, 105), (6, 206)),
                "order_totals": ((3, 103), (4, 104), (5, 105), (6, 206)),
            },
        ),
        PostgresReservedWordModelsE2ETestCase(
            description="tables and a delete_insert incremental named with spaces rebuild",
            models={
                "large_orders": (
                    "MODEL (description 'Orders over 102 cents.', materialized table,\n"
                    "  alias '\"large orders\"');\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders") '
                    "WHERE amount_cents > 102\n"
                ),
                "replaced_orders": (
                    "MODEL (description 'Orders replaced by id.', materialized incremental,\n"
                    "  incremental_strategy delete_insert, unique_key [order_id],\n"
                    "  alias '\"replaced orders\"');\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders")\n'
                ),
                "order_totals": (
                    "MODEL (description 'Each large order.', materialized table);\n\n"
                    'SELECT l.order_id, r.amount_cents FROM __ref("large_orders") AS l\n'
                    'JOIN __ref("replaced_orders") AS r ON r.order_id = l.order_id\n'
                ),
            },
            expected_rows={
                '"large orders"': ((3, 103), (4, 104), (5, 105), (6, 206)),
                '"replaced orders"': ((1, 101), (2, 102), (3, 103), (4, 104), (5, 105), (6, 206)),
                "order_totals": ((3, 103), (4, 104), (5, 105), (6, 206)),
            },
        ),
        PostgresReservedWordModelsE2ETestCase(
            description="a table and a delete_insert incremental with mixed-case quoted names",
            models={
                "orders": (
                    "MODEL (description 'Orders over 102 cents.', materialized table,\n"
                    "  alias '\"Orders\"');\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders") '
                    "WHERE amount_cents > 102\n"
                ),
                "replaced": (
                    "MODEL (description 'Orders replaced by id.', materialized incremental,\n"
                    "  incremental_strategy delete_insert, unique_key [order_id],\n"
                    "  alias '\"Replaced\"');\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders")\n'
                ),
            },
            expected_rows={
                '"Orders"': ((3, 103), (4, 104), (5, 105), (6, 206)),
                '"Replaced"': ((1, 101), (2, 102), (3, 103), (4, 104), (5, 105), (6, 206)),
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_reserved_or_quoted_model_names_when_rebuilding_on_postgres_then_rows_match(
    tmp_path: Path,
    test_case: PostgresReservedWordModelsE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_reserved_words")
    raw_schema_name: str = f"{schema_name}_raw"
    load_raw_orders(raw_schema_name=raw_schema_name, config=postgres_e2e_config)
    try:
        project_dir: Path = write_migration_project(
            tmp_path=tmp_path,
            schema_name=schema_name,
            raw_schema_name=raw_schema_name,
            config=postgres_e2e_config,
            models=test_case.models,
        )
        _ = build_ok(project_dir)
        execute_postgres_sql(
            sql=(
                f"INSERT INTO {raw_schema_name}.raw_orders VALUES (6, TIMESTAMP '2026-01-06', 206)"
            ),
            config=postgres_e2e_config,
        )

        for command in (("--no-color", "build"), ("--no-color", "build", "--full-refresh")):
            rebuild: subprocess.CompletedProcess[str] = run_sqb(
                command=command, project_dir=project_dir
            )

            assert rebuild.returncode == 0, rebuild.stdout + rebuild.stderr
            for relation, rows in test_case.expected_rows.items():
                assert (
                    fetch_postgres_rows(
                        sql=f"SELECT * FROM {schema_name}.{relation} ORDER BY 1",
                        config=postgres_e2e_config,
                    )
                    == rows
                ), (command, relation)
    finally:
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)
        cleanup_postgres_schema(schema_name=raw_schema_name, config=postgres_e2e_config)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresCaseCollisionE2ETestCase(
            description="a bare orders table and a quoted Orders table in one schema",
            models={
                "orders": (
                    "MODEL (description 'Orders.', materialized table);\n\n"
                    'SELECT order_id, amount_cents FROM __source("raw_orders")\n'
                ),
                "mixed_orders": (
                    "MODEL (description 'Orders over 102 cents.', materialized table,\n"
                    "  alias '\"Orders\"');\n\n"
                    'SELECT order_id FROM __source("raw_orders") WHERE amount_cents > 102\n'
                ),
            },
            expected_fragments=(
                "error[S106]:",
                "writes model 'mixed_orders' to",
                "and model 'orders' to",
                "names that differ only in case or quotes",
                "Give one of them a different alias, or move it to another schema.",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_table_names_differing_only_in_case_when_compiling_on_postgres_then_compile_refuses(
    tmp_path: Path,
    test_case: PostgresCaseCollisionE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_case_names")
    project_dir: Path = write_migration_project(
        tmp_path=tmp_path,
        schema_name=schema_name,
        raw_schema_name=f"{schema_name}_raw",
        config=postgres_e2e_config,
        models=test_case.models,
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == 1, output
    for fragment in test_case.expected_fragments:
        assert fragment in output, output
