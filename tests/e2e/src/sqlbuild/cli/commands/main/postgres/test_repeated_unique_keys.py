"""PostgreSQL E2E coverage: repeated unique_key rows fail a keyed build or settle by newest_by."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_postgres_project_toml,
    build_unique_schema_name,
    cleanup_postgres_schema,
    ensure_postgres_schema_ready,
    execute_postgres_sql,
    fetch_postgres_rows,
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
def test_given_repeated_unique_keys_when_building_on_postgres_then_the_strategy_settles_them(
    test_case: RepeatedKeyBuildE2ETestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="repeated_keys")
    ensure_postgres_schema_ready(schema_name=schema, config=postgres_e2e_config)
    warehouse: RepeatedKeyWarehouse = RepeatedKeyWarehouse(
        project_toml=build_postgres_project_toml(
            project_name="repeated_keys", schema_name=schema, config=postgres_e2e_config
        ),
        source_schema=schema,
        raw_relation=f"{schema}.raw_orders",
        target_relation=f"{schema}.orders",
        create_raw_orders="CREATE TABLE {raw} (order_id TEXT, version INTEGER, status TEXT)",
        execute=lambda sql: execute_postgres_sql(sql=sql, config=postgres_e2e_config),
        rows=lambda sql: fetch_postgres_rows(sql=sql, config=postgres_e2e_config),
    )

    try:
        run_repeated_key_case(test_case=test_case, warehouse=warehouse, tmp_path=tmp_path)
    finally:
        cleanup_postgres_schema(schema_name=schema, config=postgres_e2e_config)
