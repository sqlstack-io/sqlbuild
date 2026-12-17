"""DuckDB E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DeclaredNullabilityTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    DECLARED_NULLABILITY_CASES,
    execute_duckdb,
    query_duckdb,
    run_declared_nullability_builds,
)


@pytest.mark.parametrize(
    "test_case",
    [DeclaredNullabilityTestCase(**asdict(case)) for case in DECLARED_NULLABILITY_CASES],
    ids=lambda case: case.description,
)
def test_given_declared_columns_when_building_on_duckdb_then_nullability_follows_them(
    test_case: DeclaredNullabilityTestCase,
    tmp_path: Path,
) -> None:
    db_path: Path = tmp_path / "declared_nullability.duckdb"
    execute_duckdb(db_path=db_path, sql="SELECT 1")
    project_toml: str = (
        'name = "declared_nullability"\nadapter = "duckdb"\n\n'
        f'[connection]\ndatabase = "{db_path}"\n'
    )
    result: subprocess.CompletedProcess[str] = run_declared_nullability_builds(
        materialized=test_case.materialized,
        contract=test_case.contract,
        builds=test_case.builds,
        project_toml=project_toml,
        types={"int": "INTEGER", "big": "BIGINT", "text": "VARCHAR"},
        tmp_path=tmp_path,
    )
    stored: tuple[tuple[str, bool], ...] = tuple(
        (str(row[0]), bool(row[1]))
        for row in query_duckdb(
            db_path=db_path,
            sql="SELECT column_name, is_nullable = 'YES' FROM information_schema.columns "
            "WHERE table_name = 'orders' ORDER BY column_name",
        )
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert stored == test_case.expected_nullable, output
