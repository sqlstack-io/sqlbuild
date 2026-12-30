"""DuckDB relative file paths in model SQL resolve from the project directory, and a path built by an expression stops compile."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DuckdbRelativeFilePathE2ETestCase,
    DuckdbUnspliceableFilePathE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import REPO_ROOT, query_duckdb, run_sqb

_EDGE_CASES: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases"


@pytest.mark.parametrize(
    "test_case",
    [
        DuckdbRelativeFilePathE2ETestCase(
            description="read_csv", model="orders_from_file", expected_rows=(("project",),)
        ),
        DuckdbRelativeFilePathE2ETestCase(
            description="a quoted file scan", model="orders_scanned", expected_rows=(("project",),)
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_started_from_another_folder_when_a_model_reads_a_relative_file_then_it_reads_the_projects(
    test_case: DuckdbRelativeFilePathE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "duckdb_relative_file_paths"
    shutil.copytree(_EDGE_CASES / "duckdb_relative_file_paths", project_dir)
    elsewhere: Path = tmp_path / "elsewhere"
    (elsewhere / "data").mkdir(parents=True)
    _ = (elsewhere / "data" / "orders.csv").write_text("order_id,origin\n1,elsewhere\n")

    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--select", test_case.model),
        project_dir=project_dir,
        working_dir=elsewhere,
    )

    output: str = built.stdout + built.stderr
    assert built.returncode == 0, output
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "shop.duckdb", sql=f"SELECT origin FROM main.{test_case.model}"
    )
    assert tuple(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        DuckdbUnspliceableFilePathE2ETestCase(
            description="a path built by concatenation",
            expected_code="P030",
            expected_model="orders_from_built_path",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_file_path_built_by_an_expression_when_compiling_then_p030_stops_it(
    test_case: DuckdbUnspliceableFilePathE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "duckdb_unspliceable_file_path"
    shutil.copytree(_EDGE_CASES / "duckdb_unspliceable_file_path", project_dir)

    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )

    output: str = compiled.stdout + compiled.stderr
    assert compiled.returncode != 0, output
    assert test_case.expected_code in output, output
    assert test_case.expected_model in output, output
