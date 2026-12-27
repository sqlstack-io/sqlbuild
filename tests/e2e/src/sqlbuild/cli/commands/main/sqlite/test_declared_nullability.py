"""SQLite E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlite._test_types import (
    DeclaredNullabilityTestCase,
    SqliteDeclaredDecimalTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlite.helpers import sqlite_rows
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    DECLARED_NULLABILITY_CASES,
    run_declared_nullability_builds,
)


@pytest.mark.parametrize(
    "test_case",
    [DeclaredNullabilityTestCase(**asdict(case)) for case in DECLARED_NULLABILITY_CASES],
    ids=lambda case: case.description,
)
def test_given_declared_columns_when_building_on_sqlite_then_nullability_follows_them(
    test_case: DeclaredNullabilityTestCase,
    tmp_path: Path,
) -> None:
    db_path: Path = tmp_path / "declared_nullability.sqlite"
    project_toml: str = (
        'name = "declared_nullability"\nadapter = "sqlite"\ndefault_target = "dev"\n\n'
        f'[connection]\npath = "{db_path}"\n\n[targets.dev]\nschema = "analytics"\n'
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
        (str(row[0]), not row[1])
        for row in sqlite_rows(
            db_path=db_path,
            sql="SELECT name, \"notnull\" FROM pragma_table_info('analytics__orders') ORDER BY name",
        )
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert stored == test_case.expected_nullable, output


@pytest.mark.parametrize(
    "test_case",
    [
        SqliteDeclaredDecimalTestCase(
            description="a table keeps exact decimal text when nullable false rebuilds it",
            materialized="table",
            runs=1,
            expected_rows=(("text", "10.50", "text", "1234567.89"),),
        ),
        SqliteDeclaredDecimalTestCase(
            description="an incremental delta keeps exact decimal text when it is rebuilt",
            materialized="incremental, incremental_strategy append",
            runs=2,
            expected_rows=(
                ("text", "10.50", "text", "1234567.89"),
                ("text", "10.50", "text", "1234567.89"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_decimal_columns_when_nullable_false_rebuilds_on_sqlite_then_values_are_kept(
    test_case: SqliteDeclaredDecimalTestCase, tmp_path: Path
) -> None:
    db_path: Path = tmp_path / "declared_decimal.sqlite"
    result: subprocess.CompletedProcess[str] = run_declared_nullability_builds(
        materialized=test_case.materialized,
        contract="",
        builds=(
            (
                "amount (type DECIMAL(10,2), nullable false), total (type DECIMAL(20,2))",
                "CAST('10.50' AS DECIMAL(10,2)) AS amount, CAST('1234567.89' AS DECIMAL(20,2)) AS total",
            ),
        )
        * test_case.runs,
        project_toml='name = "declared_decimal"\nadapter = "sqlite"\ndefault_target = "dev"\n\n'
        f'[connection]\npath = "{db_path}"\n\n[targets.dev]\nschema = "analytics"\n',
        types={},
        tmp_path=tmp_path,
    )
    rows: tuple[tuple[object, ...], ...] = sqlite_rows(
        db_path=db_path,
        sql="SELECT typeof(amount), amount, typeof(total), total FROM analytics__orders",
    )

    assert result.returncode == 0, result.stdout + result.stderr
    assert rows == test_case.expected_rows, result.stdout + result.stderr
