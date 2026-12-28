"""DuckDB date arithmetic compiles and builds as DuckDB runs it: a DATE compared with `DATE - INTERVAL`, and `date_add(date, interval)`."""

from __future__ import annotations

import shutil
import subprocess
from datetime import date, datetime
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DuckdbDateArithmeticE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import REPO_ROOT, query_duckdb, run_sqb

_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/duckdb_date_arithmetic"


@pytest.mark.parametrize(
    "test_case",
    [
        DuckdbDateArithmeticE2ETestCase(
            description="a DATE compared with a DATE minus an interval joins as DuckDB compares them",
            model="day_before",
            query="SELECT event_date, previous_amount FROM main.day_before",
            expected_rows=((date(2024, 1, 2), None),),
        ),
        DuckdbDateArithmeticE2ETestCase(
            description="date_add of a date and an interval is DuckDB's, returning a timestamp",
            model="next_year",
            query="SELECT next_year FROM main.next_year",
            expected_rows=((datetime(2025, 1, 2),),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_duckdb_date_arithmetic_when_building_then_it_compiles_and_returns_duckdbs_rows(
    test_case: DuckdbDateArithmeticE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "duckdb_date_arithmetic"
    shutil.copytree(_FIXTURE, project_dir)

    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", f"+{test_case.model}"),
        project_dir=project_dir,
    )

    output: str = built.stdout + built.stderr
    assert built.returncode == 0, output
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "shop.duckdb", sql=test_case.query
    )
    assert tuple(rows) == test_case.expected_rows, output
