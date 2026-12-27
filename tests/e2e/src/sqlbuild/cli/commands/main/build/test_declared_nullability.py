"""DuckDB E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DeclaredNullabilityTestCase,
    DuckDbDeclaredNullabilityModelTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    DECLARED_NULLABILITY_CASES,
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_declared_nullability_builds,
    run_sqb,
)

_RAW_ORDERS_SQL: str = (
    "CREATE TABLE raw_orders (order_id INTEGER, amount BIGINT, order_date TIMESTAMP); "
    "INSERT INTO raw_orders VALUES (1, 5, '2026-07-01 08:00:00'), (2, 6, '2026-07-02 09:00:00')"
)
_MICROBATCH_HEADER: str = (
    "materialized incremental, incremental_strategy delete_insert, incremental_mode microbatch, "
    "microbatch_strategy watermark, cursor_watermark_mode all, cursor order_date, "
    "cursor_type timestamp, cursor_grain day, cursor_start '2026-07-01', "
    "cursor_inputs (raw_orders (column order_date, roles [filter, watermark])), batch_size 1d"
)
_ORDER_COLUMNS: str = (
    "columns (order_id (type INTEGER), amount (type BIGINT, nullable false), "
    "order_date (type TIMESTAMP))"
)


@pytest.mark.parametrize(
    "test_case",
    [DeclaredNullabilityTestCase(**asdict(case)) for case in DECLARED_NULLABILITY_CASES],
    ids=lambda case: case.description,
)
def test_given_declared_columns_when_building_on_duckdb_then_nullability_follows_them(
    test_case: DeclaredNullabilityTestCase,
    tmp_path: Path,
) -> None:
    db_path: Path = tmp_path / "declared_nullability.duckdb"
    execute_duckdb(db_path=db_path, sql="SELECT 1")
    project_toml: str = (
        'name = "declared_nullability"\nadapter = "duckdb"\n\n'
        f'[connection]\ndatabase = "{db_path}"\n'
    )
    result: subprocess.CompletedProcess[str] = run_declared_nullability_builds(
        materialized=test_case.materialized,
        contract=test_case.contract,
        builds=test_case.builds,
        project_toml=project_toml,
        types={"int": "INTEGER", "big": "BIGINT", "text": "VARCHAR"},
        tmp_path=tmp_path,
    )
    stored: tuple[tuple[str, bool], ...] = tuple(
        (str(row[0]), bool(row[1]))
        for row in query_duckdb(
            db_path=db_path,
            sql="SELECT column_name, is_nullable = 'YES' FROM information_schema.columns "
            "WHERE table_name = 'orders' ORDER BY column_name",
        )
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert stored == test_case.expected_nullable, output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckDbDeclaredNullabilityModelTestCase(
            description="a microbatch model's first window stores nullable false as NOT NULL",
            settings="",
            model_sql=f'MODEL (description "Orders.", {_MICROBATCH_HEADER}, {_ORDER_COLUMNS});\n'
            'SELECT order_id, amount, order_date FROM __source("raw_orders")\n'
            "WHERE order_date >= __cursor_start() AND order_date < __cursor_end()\n",
            expected_exit_code=0,
            expected_fragments=(),
            expected_nullable=(("amount", False), ("order_date", True), ("order_id", True)),
        ),
        DuckDbDeclaredNullabilityModelTestCase(
            description="a snapshot with a NULL in a nullable false column fails and writes nothing",
            settings="",
            model_sql='MODEL (description "Orders.", materialized snapshot, '
            "unique_key [order_id], snapshot_strategy timestamp, updated_at order_date, "
            f"contract none, {_ORDER_COLUMNS});\n"
            "SELECT order_id, CAST(NULL AS BIGINT) AS amount, order_date "
            'FROM __source("raw_orders")\n',
            expected_exit_code=1,
            expected_fragments=("R017", "amount in 2 rows"),
            expected_nullable=(),
        ),
        DuckDbDeclaredNullabilityModelTestCase(
            description="immediate table promotion refuses nullable false before writing",
            settings='\n[settings]\ntable_promotion_mode = "immediate"\n',
            model_sql='MODEL (description "Orders.", materialized table, columns ('
            'order_id (description "Order id."), amount (description "Amount.", nullable false)));\n'
            'SELECT order_id, amount FROM __source("raw_orders")\n',
            expected_exit_code=1,
            expected_fragments=("nullable false columns need staged promotion",),
            expected_nullable=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_nullable_false_when_building_other_materializations_on_duckdb_then_it_holds(
    test_case: DuckDbDeclaredNullabilityModelTestCase, tmp_path: Path
) -> None:
    db_path: Path = tmp_path / "declared_nullability.duckdb"
    execute_duckdb(db_path=db_path, sql=_RAW_ORDERS_SQL)
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="declared_nullability",
        repo_files={
            "sqlbuild_project.toml": 'name = "declared_nullability"\nadapter = "duckdb"\n\n'
            f'[connection]\ndatabase = "{db_path}"\n{test_case.settings}',
            "sql/sources/raw.yml": "sources:\n  - name: raw_orders\n    description: Orders.\n"
            "    schema: main\n    table: raw_orders\n",
            "sql/models/orders.sql": test_case.model_sql,
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert (
        tuple(
            (str(row[0]), bool(row[1]))
            for row in query_duckdb(
                db_path=db_path,
                sql="SELECT column_name, is_nullable = 'YES' FROM information_schema.columns "
                "WHERE table_name = 'orders' ORDER BY column_name",
            )
        )
        == test_case.expected_nullable
    ), output
