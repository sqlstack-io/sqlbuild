"""DuckDB E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.shared._test_types import (
    DeclaredNullabilityE2ETestCase,
    NullabilityWarehouse,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    DECLARED_NULLABILITY_CASES,
    query_duckdb,
    run_declared_nullability_case,
)


@pytest.mark.parametrize("test_case", DECLARED_NULLABILITY_CASES, ids=lambda case: case.description)
def test_given_declared_columns_when_building_on_duckdb_then_nullability_follows_them(
    test_case: DeclaredNullabilityE2ETestCase, tmp_path: Path
) -> None:
    db_path: Path = tmp_path / "declared_nullability.duckdb"
    warehouse: NullabilityWarehouse = NullabilityWarehouse(
        project_toml='name = "declared_nullability"\nadapter = "duckdb"\n\n'
        f'[connection]\ndatabase = "{db_path}"\n',
        types={"int": "INTEGER", "big": "BIGINT", "text": "VARCHAR"},
        nullable_columns=lambda: (
            tuple(
                (str(row[0]), bool(row[1]))
                for row in query_duckdb(
                    db_path=db_path,
                    sql="SELECT column_name, is_nullable = 'YES' FROM information_schema.columns "
                    "WHERE table_name = 'orders' ORDER BY column_name",
                )
            )
            if db_path.exists()
            else ()
        ),
    )

    run_declared_nullability_case(test_case=test_case, warehouse=warehouse, tmp_path=tmp_path)
