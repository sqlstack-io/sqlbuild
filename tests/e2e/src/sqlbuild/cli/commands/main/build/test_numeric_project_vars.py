"""E2E coverage: numeric vars render as plain decimals, so DuckDB reads them as decimals."""

from __future__ import annotations

import subprocess
from decimal import Decimal
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    NumericProjectVarE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_DECIMAL_VARS: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/decimal_vars"


@pytest.mark.parametrize(
    "test_case",
    [
        NumericProjectVarE2ETestCase(
            description="defaults below 1e-4 and above 1e16 build as decimals",
            vars_args=(),
            expected_columns=(
                ("tiny", "DECIMAL(7,6)", Decimal("0.000001")),
                ("huge", "DECIMAL(19,1)", Decimal("100000000000000000.0")),
                ("large", "DOUBLE", 1e37),
                ("whole", "INTEGER", 3),
            ),
            expected_literals=(
                "0.000001 AS tiny",
                "100000000000000000.0 AS huge",
                "1e+37 AS large",
            ),
        ),
        NumericProjectVarE2ETestCase(
            description="--vars overrides build as decimals",
            vars_args=("--vars", "tiny=0.0000002", "--vars", "huge=2.5e17"),
            expected_columns=(
                ("tiny", "DECIMAL(8,7)", Decimal("0.0000002")),
                ("huge", "DECIMAL(19,1)", Decimal("250000000000000000.0")),
                ("large", "DOUBLE", 1e37),
                ("whole", "INTEGER", 3),
            ),
            expected_literals=("0.0000002 AS tiny", "250000000000000000.0 AS huge"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_numeric_vars_when_building_on_duckdb_then_columns_are_decimals(
    test_case: NumericProjectVarE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="decimal_vars",
        repo_files={
            name: (_DECIMAL_VARS / name).read_text(encoding="utf-8")
            for name in ("sqlbuild_project.toml", "sql/models/var_values.sql")
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", *test_case.vars_args), project_dir=project_dir
    )

    assert result.returncode == 0, result.stdout + result.stderr
    compiled: str = (project_dir / "target/compiled/sql/models/var_values.sql").read_text(
        encoding="utf-8"
    )
    types: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "shop.duckdb",
        sql=(
            "SELECT column_name, data_type FROM information_schema.columns "
            "WHERE table_name = 'var_values' ORDER BY ordinal_position"
        ),
    )
    values: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "shop.duckdb",
        sql="SELECT tiny, huge, large, whole FROM main.var_values",
    )
    assert [literal in compiled for literal in test_case.expected_literals] == [True] * len(
        test_case.expected_literals
    ), compiled
    assert types == [(column, kind) for column, kind, _ in test_case.expected_columns]
    assert values == [tuple(value for _, _, value in test_case.expected_columns)]


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
