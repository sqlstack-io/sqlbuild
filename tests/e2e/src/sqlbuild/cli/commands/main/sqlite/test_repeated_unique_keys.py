"""SQLite E2E coverage: repeated unique_key rows fail a keyed build or settle by newest_by."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlite.helpers import execute_sqlite, sqlite_rows
from tests.e2e.src.sqlbuild.cli.commands.shared._test_types import (
    RepeatedKeyBuildE2ETestCase,
    RepeatedKeyWarehouse,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPEATED_KEY_CASES,
    run_repeated_key_case,
)


@pytest.mark.parametrize("test_case", REPEATED_KEY_CASES, ids=lambda case: case.description)
def test_given_repeated_unique_keys_when_building_on_sqlite_then_the_strategy_settles_them(
    test_case: RepeatedKeyBuildE2ETestCase, tmp_path: Path
) -> None:
    db_path: Path = tmp_path / "repeated_keys.sqlite"
    warehouse: RepeatedKeyWarehouse = RepeatedKeyWarehouse(
        project_toml='name = "repeated_keys"\nadapter = "sqlite"\ndefault_target = "dev"\n\n'
        f'[connection]\npath = "{db_path}"\n\n[targets.dev]\nschema = "analytics"\n',
        source_schema="main",
        raw_relation="raw_orders",
        target_relation='"analytics__orders"',
        create_raw_orders="CREATE TABLE {raw} (order_id TEXT, version INTEGER, status TEXT)",
        execute=lambda sql: execute_sqlite(db_path=db_path, sql=sql),
        rows=lambda sql: sqlite_rows(db_path=db_path, sql=sql),
    )

    run_repeated_key_case(test_case=test_case, warehouse=warehouse, tmp_path=tmp_path)
