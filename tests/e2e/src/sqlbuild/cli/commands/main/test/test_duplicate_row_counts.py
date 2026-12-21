"""E2E tests comparing SQL test rows that repeat as a multiset through sqb test."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.test._test_types import (
    DuplicateRowCountsE2ETestCase,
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

_MACRO_FILES: dict[str, str] = {
    "sql/macros/python/arithmetic.py": (
        'def double(value: str) -> str:\n    return f"({value} * 2)"\n'
    ),
    "sql/models/doubled_orders.sql": (
        "MODEL (description 'Orders with doubled identifiers.');\n\n"
        'SELECT @py.double("order_id") AS doubled FROM __ref("base_orders")\n'
    ),
}


def _orders_test(*, mocked: str, expected: str) -> dict[str, str]:
    return {
        "tests/unit/test_rows.sql": (
            "TEST();\n\nWITH\n"
            f"__ref__base_orders AS (SELECT order_id FROM (VALUES {mocked}) AS v(order_id)),\n"
            f"__expected__orders AS (SELECT order_id FROM (VALUES {expected}) AS v(order_id))\n"
            "SELECT 1\n"
        )
    }


def _macro_test(*, actual: str, expected: str) -> dict[str, str]:
    return {
        **_MACRO_FILES,
        "tests/unit/test_rows.sql": (
            'TEST (mode macro, name "doubles");\n\nWITH\n'
            "input_values AS (SELECT x FROM (VALUES (1), (2), (2)) AS v(x)),\n"
            f"__macro_actual__ AS ({actual}),\n"
            f"__macro_expected__ AS ({expected})\n"
            "SELECT 1\n"
        ),
    }


@pytest.mark.parametrize(
    "test_case",
    [
        DuplicateRowCountsE2ETestCase(
            description="model test fails when a row repeats more often than expected",
            files=_orders_test(mocked="(1), (2), (2)", expected="(1), (1), (2)"),
            expected_exit_code=1,
            expected_stdout_fragments=("FAIL=1", "1 missing, 1 extra (3 expected, 3 actual)"),
        ),
        DuplicateRowCountsE2ETestCase(
            description="model test passes when the same rows repeat in another order",
            files=_orders_test(mocked="(2), (1), (1)", expected="(1), (1), (2)"),
            expected_exit_code=0,
            expected_stdout_fragments=("PASS=1",),
        ),
        DuplicateRowCountsE2ETestCase(
            description="macro test with named columns fails when duplicate counts differ",
            files=_macro_test(
                actual='SELECT @py.double("x") AS doubled FROM input_values',
                expected="SELECT doubled FROM (VALUES (2), (2), (4)) AS v(doubled)",
            ),
            expected_exit_code=1,
            expected_stdout_fragments=("FAIL=1", "1 missing, 1 extra (3 expected, 3 actual)"),
        ),
        DuplicateRowCountsE2ETestCase(
            description="macro test with an unnamed actual column fails when duplicate counts differ",
            files=_macro_test(
                actual='SELECT @py.double("x") FROM input_values',
                expected="SELECT twice FROM (VALUES (2), (2), (4)) AS v(twice)",
            ),
            expected_exit_code=1,
            expected_stdout_fragments=("FAIL=1", "1 missing, 1 extra (3 expected, 3 actual)"),
        ),
        DuplicateRowCountsE2ETestCase(
            description="macro test with an unnamed actual column passes when duplicate counts match",
            files=_macro_test(
                actual='SELECT @py.double("x") FROM input_values',
                expected="SELECT twice FROM (VALUES (4), (2), (4)) AS v(twice)",
            ),
            expected_exit_code=0,
            expected_stdout_fragments=("PASS=1",),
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
    fragment: str
    for fragment in test_case.expected_stdout_fragments:
        assert fragment in result.stdout, result.stdout
