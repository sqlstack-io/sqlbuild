"""SQL Server E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    fetch_sqlserver_rows,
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
def test_given_declared_columns_when_building_on_sqlserver_then_nullability_follows_them(
    test_case: DeclaredNullabilityE2ETestCase, tmp_path: Path
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema: str = build_unique_schema_name(prefix="declared_nullability")
    ensure_sqlserver_schema_ready(schema_name=schema, config=config)
    warehouse: NullabilityWarehouse = NullabilityWarehouse(
        project_toml=build_sqlserver_project_toml(
            project_name="declared_nullability", schema_name=schema, config=config
        ),
        types={"int": "INT", "big": "BIGINT", "text": "NVARCHAR"},
        nullable_columns=lambda: tuple(
            (str(row[0]), bool(row[1]))
            for row in fetch_sqlserver_rows(
                sql="SELECT name, is_nullable FROM sys.columns "
                f"WHERE object_id = OBJECT_ID(N'[{schema}].[orders]') ORDER BY name",
                config=config,
            )
        ),
    )

    try:
        run_declared_nullability_case(test_case=test_case, warehouse=warehouse, tmp_path=tmp_path)
    finally:
        cleanup_sqlserver_schema(schema_name=schema, config=config)
