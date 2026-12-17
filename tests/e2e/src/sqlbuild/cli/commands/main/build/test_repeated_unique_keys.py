"""DuckDB E2E coverage: repeated unique_key rows fail a keyed build or settle by newest_by."""

from __future__ import annotations

import subprocess
from pathlib import Path

import duckdb
import pytest

from tests.e2e.src.sqlbuild.cli.commands.shared._test_types import (
    RepeatedKeyBuildE2ETestCase,
    RepeatedKeyWarehouse,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPEATED_KEY_CASES,
    prepare_inline_project,
    query_duckdb,
    run_repeated_key_case,
    run_sqb,
)


def _execute(db_path: Path, sql: str) -> None:
    with duckdb.connect(str(db_path)) as connection:
        connection.execute(sql)


def _rows(db_path: Path, sql: str) -> tuple[tuple[object, ...], ...]:
    return tuple(tuple(row) for row in query_duckdb(db_path=db_path, sql=sql))


@pytest.mark.parametrize("test_case", REPEATED_KEY_CASES, ids=lambda case: case.description)
def test_given_repeated_unique_keys_when_building_on_duckdb_then_the_strategy_settles_them(
    test_case: RepeatedKeyBuildE2ETestCase, tmp_path: Path
) -> None:
    db_path: Path = tmp_path / "repeated_keys.duckdb"
    warehouse: RepeatedKeyWarehouse = RepeatedKeyWarehouse(
        project_toml='name = "repeated_keys"\nadapter = "duckdb"\n\n'
        f'[connection]\ndatabase = "{db_path}"\n',
        source_schema="main",
        raw_relation="main.raw_orders",
        target_relation="main.orders",
        create_raw_orders="CREATE TABLE {raw} (order_id VARCHAR, version INTEGER, status VARCHAR)",
        execute=lambda sql: _execute(db_path, sql),
        rows=lambda sql: _rows(db_path, sql),
    )

    run_repeated_key_case(test_case=test_case, warehouse=warehouse, tmp_path=tmp_path)


def test_given_project_defaults_for_repeated_keys_when_building_then_only_merges_inherit_them(
    tmp_path: Path,
) -> None:
    db_path: Path = tmp_path / "defaults_keys.duckdb"
    query: str = 'SELECT order_id, version, status FROM __source("raw_orders")\n'
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="defaults_keys",
        repo_files={
            "sqlbuild_project.toml": 'name = "defaults_keys"\nadapter = "duckdb"\n\n'
            f'[connection]\ndatabase = "{db_path}"\n\n'
            '[defaults]\non_duplicate_keys = "dedupe"\nnewest_by = ["version"]\n',
            "sql/sources/raw.yml": "sources:\n  - name: raw_orders\n"
            "    description: Order updates.\n    schema: main\n    table: raw_orders\n",
            "sql/models/orders_table.sql": 'MODEL (description "Every order update.", '
            f"materialized table);\n\n{query}",
            "sql/models/orders_merged.sql": 'MODEL (description "Newest update per order.", '
            f"materialized incremental, incremental_strategy merge, unique_key order_id);\n\n{query}",
            "sql/models/orders_strict.sql": 'MODEL (description "One update per order.", '
            "materialized incremental, incremental_strategy merge, unique_key order_id, "
            f"on_duplicate_keys fail);\n\n{query}",
        },
    )
    builds: list[subprocess.CompletedProcess[str]] = []
    rows: str
    for rows in ("('O-1', 1, 'packed')", "('O-2', 1, 'packed'), ('O-2', 2, 'shipped')"):
        _execute(db_path, "DROP TABLE IF EXISTS main.raw_orders")
        _execute(
            db_path, "CREATE TABLE main.raw_orders (order_id VARCHAR, version INT, status VARCHAR)"
        )
        _execute(db_path, f"INSERT INTO main.raw_orders VALUES {rows}")
        builds.append(run_sqb(command=("--no-color", "build"), project_dir=project_dir))
    first, second = builds
    output: str = second.stdout + second.stderr

    assert first.returncode == 0, first.stdout + first.stderr
    assert second.returncode == 1, output
    assert "model 'orders_strict' produced 1 unique_key order_id values more than once" in output
    assert _rows(db_path, "SELECT * FROM main.orders_table ORDER BY ALL") == (
        ("O-2", 1, "packed"),
        ("O-2", 2, "shipped"),
    )
    assert _rows(db_path, "SELECT * FROM main.orders_merged ORDER BY ALL") == (
        ("O-1", 1, "packed"),
        ("O-2", 2, "shipped"),
    )
    assert _rows(db_path, "SELECT * FROM main.orders_strict ORDER BY ALL") == (
        ("O-1", 1, "packed"),
    )
