"""PostgreSQL E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_postgres_project_toml,
    build_unique_schema_name,
    cleanup_postgres_schema,
    ensure_postgres_schema_ready,
    fetch_postgres_rows,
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
def test_given_declared_columns_when_building_on_postgres_then_nullability_follows_them(
    test_case: DeclaredNullabilityE2ETestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="declared_nullability")
    ensure_postgres_schema_ready(schema_name=schema, config=postgres_e2e_config)
    warehouse: NullabilityWarehouse = NullabilityWarehouse(
        project_toml=build_postgres_project_toml(
            project_name="declared_nullability", schema_name=schema, config=postgres_e2e_config
        ),
        types={"int": "INTEGER", "big": "BIGINT", "text": "VARCHAR"},
        nullable_columns=lambda: tuple(
            (str(row[0]), bool(row[1]))
            for row in fetch_postgres_rows(
                sql="SELECT column_name, is_nullable = 'YES' FROM information_schema.columns "
                f"WHERE table_schema = '{schema}' AND table_name = 'orders' ORDER BY column_name",
                config=postgres_e2e_config,
            )
        ),
    )

    try:
        run_declared_nullability_case(test_case=test_case, warehouse=warehouse, tmp_path=tmp_path)
    finally:
        cleanup_postgres_schema(schema_name=schema, config=postgres_e2e_config)
