"""DuckDB E2E coverage: repeated unique_key rows fail a keyed build or settle by newest_by."""

from __future__ import annotations

from pathlib import Path

import duckdb
import pytest

from tests.e2e.src.sqlbuild.cli.commands.shared._test_types import (
    RepeatedKeyBuildE2ETestCase,
    RepeatedKeyWarehouse,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPEATED_KEY_CASES,
    query_duckdb,
    run_repeated_key_case,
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
