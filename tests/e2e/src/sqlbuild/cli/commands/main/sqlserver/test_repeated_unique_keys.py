"""SQL Server E2E coverage: repeated unique_key rows fail a keyed build or settle by newest_by."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    execute_sqlserver_sql,
    fetch_sqlserver_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared._test_types import (
    RepeatedKeyBuildE2ETestCase,
    RepeatedKeyWarehouse,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPEATED_KEY_CASES,
    run_repeated_key_case,
)


@pytest.mark.parametrize("test_case", REPEATED_KEY_CASES, ids=lambda case: case.description)
def test_given_repeated_unique_keys_when_building_on_sqlserver_then_the_strategy_settles_them(
    test_case: RepeatedKeyBuildE2ETestCase, tmp_path: Path
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema: str = build_unique_schema_name(prefix="repeated_keys")
    ensure_sqlserver_schema_ready(schema_name=schema, config=config)
    warehouse: RepeatedKeyWarehouse = RepeatedKeyWarehouse(
        project_toml=build_sqlserver_project_toml(
            project_name="repeated_keys", schema_name=schema, config=config
        ),
        source_schema=schema,
        raw_relation=f"[{schema}].[raw_orders]",
        target_relation=f"[{schema}].[orders]",
        create_raw_orders=(
            "CREATE TABLE {raw} (order_id NVARCHAR(20), version INT, status NVARCHAR(20))"
        ),
        execute=lambda sql: execute_sqlserver_sql(sql=sql, config=config),
        rows=lambda sql: fetch_sqlserver_rows(sql=sql, config=config),
    )

    try:
        run_repeated_key_case(test_case=test_case, warehouse=warehouse, tmp_path=tmp_path)
    finally:
        cleanup_sqlserver_schema(schema_name=schema, config=config)
