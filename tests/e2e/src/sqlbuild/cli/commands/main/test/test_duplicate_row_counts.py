"""E2E tests comparing SQL test rows that repeat as a multiset through sqb test."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.test._test_types import (
    DuplicateRowCountsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.test.helpers import (
    duplicate_rows_macro_test_files,
    duplicate_rows_model_test_files,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "duplicate_rows"\nadapter = "duckdb"\n\n'
        '[connection]\ndatabase = "duplicate_rows.duckdb"\n\n'
        '[defaults]\nmaterialized = "table"\n'
    ),
    "sql/models/base_orders.sql": "MODEL (description 'Base orders.');\n\nSELECT 1 AS order_id\n",
    "sql/models/orders.sql": (
        "MODEL (description 'Orders read from the base orders.');\n\n"
        'SELECT order_id FROM __ref("base_orders")\n'
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        DuplicateRowCountsE2ETestCase(
            description="model test fails when a row repeats more often than expected",
            files=duplicate_rows_model_test_files(mocked="(1), (2), (2)", expected="(1), (1), (2)"),
            expected_exit_code=1,
            expected_output_fragments=("FAIL=1", "1 missing, 1 extra (3 expected, 3 actual)"),
        ),
        DuplicateRowCountsE2ETestCase(
            description="model test passes when the same rows repeat in another order",
            files=duplicate_rows_model_test_files(mocked="(2), (1), (1)", expected="(1), (1), (2)"),
            expected_exit_code=0,
            expected_output_fragments=("PASS=1",),
        ),
        DuplicateRowCountsE2ETestCase(
            description="macro test with named columns fails when duplicate counts differ",
            files=duplicate_rows_macro_test_files(
                actual='SELECT @py.double("x") AS doubled FROM input_values',
                expected="SELECT doubled FROM (VALUES (2), (2), (4)) AS v(doubled)",
            ),
            expected_exit_code=1,
            expected_output_fragments=("FAIL=1", "1 missing, 1 extra (3 expected, 3 actual)"),
        ),
        DuplicateRowCountsE2ETestCase(
            description="macro test with an unnamed actual column fails when duplicate counts differ",
            files=duplicate_rows_macro_test_files(
                actual='SELECT @py.double("x") FROM input_values',
                expected="SELECT twice FROM (VALUES (2), (2), (4)) AS v(twice)",
            ),
            expected_exit_code=1,
            expected_output_fragments=("FAIL=1", "1 missing, 1 extra (3 expected, 3 actual)"),
        ),
        DuplicateRowCountsE2ETestCase(
            description="macro test with an unnamed actual column passes when duplicate counts match",
            files=duplicate_rows_macro_test_files(
                actual='SELECT @py.double("x") FROM input_values',
                expected="SELECT twice FROM (VALUES (4), (2), (4)) AS v(twice)",
            ),
            expected_exit_code=0,
            expected_output_fragments=("PASS=1",),
        ),
        DuplicateRowCountsE2ETestCase(
            description="macro test whose expected columns repeat a name fails before it runs",
            files=duplicate_rows_macro_test_files(
                actual='SELECT @py.double("x") AS a, @py.double("x") AS b FROM input_values',
                expected="SELECT twice, twice FROM (VALUES (2), (2), (4)) AS v(twice)",
            ),
            expected_exit_code=1,
            expected_output_fragments=(
                "error[P028]",
                "the columns of __macro_expected__ can't be read",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_repeated_rows_when_testing_then_each_row_count_must_match(
    test_case: DuplicateRowCountsE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="duplicate_rows",
        repo_files={**_PROJECT_FILES, **test_case.files},
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "test"),
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    output: str = result.stdout + result.stderr
    fragment: str
    for fragment in test_case.expected_output_fragments:
        assert fragment in output, output
