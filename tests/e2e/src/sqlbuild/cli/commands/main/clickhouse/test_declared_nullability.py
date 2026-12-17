"""ClickHouse E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    build_clickhouse_project_toml,
    build_unique_schema_name,
    cleanup_clickhouse_schema,
    create_clickhouse_schema,
    fetch_clickhouse_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared._test_types import (
    DeclaredNullabilityE2ETestCase,
    NullabilityWarehouse,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    DECLARED_NULLABILITY_CASES,
    run_declared_nullability_case,
)


@pytest.mark.parametrize("test_case", DECLARED_NULLABILITY_CASES, ids=lambda case: case.description)
def test_given_declared_columns_when_building_on_clickhouse_then_nullability_follows_them(
    test_case: DeclaredNullabilityE2ETestCase,
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="declared_nullability")
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
    warehouse: NullabilityWarehouse = NullabilityWarehouse(
        project_toml=build_clickhouse_project_toml(
            project_name="declared_nullability", schema_name=schema, config=clickhouse_e2e_config
        ),
        types={"int": "Int32", "big": "UInt64", "text": "String"},
        nullable_columns=lambda: tuple(
            (str(row[0]), bool(row[1]))
            for row in fetch_clickhouse_rows(
                config=clickhouse_e2e_config,
                sql="SELECT name, startsWith(type, 'Nullable(') FROM system.columns "
                f"WHERE database = '{schema}' AND table = 'orders' ORDER BY name",
            )
        ),
    )

    try:
        run_declared_nullability_case(test_case=test_case, warehouse=warehouse, tmp_path=tmp_path)
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
