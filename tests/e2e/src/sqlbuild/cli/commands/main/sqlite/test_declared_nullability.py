"""SQLite E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlite.helpers import sqlite_rows
from tests.e2e.src.sqlbuild.cli.commands.shared._test_types import (
    DeclaredNullabilityE2ETestCase,
    NullabilityWarehouse,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    DECLARED_NULLABILITY_CASES,
    run_declared_nullability_case,
)


@pytest.mark.parametrize("test_case", DECLARED_NULLABILITY_CASES, ids=lambda case: case.description)
def test_given_declared_columns_when_building_on_sqlite_then_nullability_follows_them(
    test_case: DeclaredNullabilityE2ETestCase, tmp_path: Path
) -> None:
    db_path: Path = tmp_path / "declared_nullability.sqlite"
    warehouse: NullabilityWarehouse = NullabilityWarehouse(
        project_toml='name = "declared_nullability"\nadapter = "sqlite"\ndefault_target = "dev"\n\n'
        f'[connection]\npath = "{db_path}"\n\n[targets.dev]\nschema = "analytics"\n',
        types={"int": "INTEGER", "big": "BIGINT", "text": "VARCHAR"},
        nullable_columns=lambda: tuple(
            (str(row[0]), not row[1])
            for row in sqlite_rows(
                db_path=db_path,
                sql="SELECT name, \"notnull\" FROM pragma_table_info('analytics__orders') "
                "ORDER BY name",
            )
        ),
    )

    run_declared_nullability_case(test_case=test_case, warehouse=warehouse, tmp_path=tmp_path)
