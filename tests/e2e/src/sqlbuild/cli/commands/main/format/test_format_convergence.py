"""E2E coverage that `sqb format` settles: a second run changes nothing."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.format._test_types import (
    FormatConvergenceTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_MACRO_PATH: str = "sql/macros/sql/poly.sql"
# A polynomial in Horner form inside a subquery whose select item has no alias, which Snowflake
# names after its text, so the formatter keeps that item's lines as written.
_HORNER_MACRO: str = (
    "MACRO (\n"
    '  description "Polynomial",\n'
    "  arguments (x FLOAT),\n"
    "  returns FLOAT,\n"
    ");\n\n"
    "CASE\n"
    "  WHEN (\n"
    "    @x\n"
    "  ) IS NULL\n"
    "  THEN NULL\n"
    "  ELSE (\n"
    "    SELECT\n"
    "      CASE\n"
    "        WHEN ABS(q) <= 0.5\n"
    "        THEN q\n"
    "        * (\n"
    "          (\n"
    "            (\n"
    "              (\n"
    "                1.5 * r + 2.5\n"
    "              )\n"
    "              * r + 3.5\n"
    "            )\n"
    "            * r + 4.5\n"
    "          )\n"
    "          * r + 5.5\n"
    "        )\n"
    "        ELSE 0\n"
    "      END\n"
    "    FROM (\n"
    "      SELECT\n"
    "        @x - 0.5 AS q,\n"
    "        0.25 - (@x - 0.5) * (@x - 0.5) AS r\n"
    "    )\n"
    "  )\n"
    "END\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        FormatConvergenceTestCase(
            description="snowflake_keeps_the_unaliased_item_where_the_first_run_left_it",
            adapter="snowflake",
            expected_second_run_unchanged=True,
            expected_check_returncode=0,
        ),
        FormatConvergenceTestCase(
            description="duckdb_settles_in_one_run",
            adapter="duckdb",
            expected_second_run_unchanged=True,
            expected_check_returncode=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_nested_macro_expression_when_formatting_twice_then_the_second_run_changes_nothing(
    test_case: FormatConvergenceTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files={
            "sqlbuild_project.toml": f'name = "shop"\nadapter = "{test_case.adapter}"\n',
            _MACRO_PATH: _HORNER_MACRO,
        },
    )

    first: subprocess.CompletedProcess[str] = run_sqb(
        project_dir=project_dir, command=("--no-color", "format", "--no-cache")
    )
    once: str = (project_dir / _MACRO_PATH).read_text(encoding="utf-8")
    second: subprocess.CompletedProcess[str] = run_sqb(
        project_dir=project_dir, command=("--no-color", "format", "--no-cache")
    )
    twice: str = (project_dir / _MACRO_PATH).read_text(encoding="utf-8")
    checked: subprocess.CompletedProcess[str] = run_sqb(
        project_dir=project_dir, command=("--no-color", "format", "--check", "--no-cache")
    )

    assert first.returncode == 0, first.stdout + first.stderr
    assert once != _HORNER_MACRO
    assert second.returncode == 0, second.stdout + second.stderr
    assert (twice == once) is test_case.expected_second_run_unchanged
    assert checked.returncode == test_case.expected_check_returncode, (
        checked.stdout + checked.stderr
    )
