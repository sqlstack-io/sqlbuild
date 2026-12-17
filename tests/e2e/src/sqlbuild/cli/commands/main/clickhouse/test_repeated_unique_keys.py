"""ClickHouse E2E coverage: repeated unique_key rows fail a keyed build or settle by newest_by."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    build_clickhouse_project_toml,
    build_unique_schema_name,
    cleanup_clickhouse_schema,
    create_clickhouse_schema,
    execute_clickhouse_sql,
    fetch_clickhouse_rows,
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
def test_given_repeated_unique_keys_when_building_on_clickhouse_then_the_strategy_settles_them(
    test_case: RepeatedKeyBuildE2ETestCase,
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="repeated_keys")
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
    warehouse: RepeatedKeyWarehouse = RepeatedKeyWarehouse(
        project_toml=build_clickhouse_project_toml(
            project_name="repeated_keys", schema_name=schema, config=clickhouse_e2e_config
        ),
        source_schema=schema,
        raw_relation=f"{schema}.raw_orders",
        target_relation=f"{schema}.orders",
        create_raw_orders=(
            "CREATE TABLE {raw} (order_id String, version Nullable(Int32), status String) "
            "ENGINE = MergeTree ORDER BY order_id"
        ),
        execute=lambda sql: execute_clickhouse_sql(config=clickhouse_e2e_config, statements=(sql,)),
        rows=lambda sql: fetch_clickhouse_rows(config=clickhouse_e2e_config, sql=sql),
    )

    try:
        run_repeated_key_case(test_case=test_case, warehouse=warehouse, tmp_path=tmp_path)
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
