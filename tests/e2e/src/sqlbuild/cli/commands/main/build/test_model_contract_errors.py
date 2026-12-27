"""E2E tests that plan and build stop on the model contract errors compile reports."""

from __future__ import annotations

import subprocess
from pathlib import Path
from textwrap import dedent

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    ModelContractErrorE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import DECLARED_KEYS_PROJECT_TOML
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_K002_COLUMN: str = "type VARCHAR"
_K002_QUERY: str = "SELECT 1 AS order_id"
_K004_COLUMN: str = "type INTEGER, key primary"
_K004_QUERY: str = "SELECT CAST(NULL AS INTEGER) AS order_id"


@pytest.mark.parametrize(
    "test_case",
    [
        ModelContractErrorE2ETestCase(
            description="plan refuses a declared type the query does not produce",
            command="plan",
            column_metadata=_K002_COLUMN,
            query=_K002_QUERY,
            expected_fragment="error[K002]",
        ),
        ModelContractErrorE2ETestCase(
            description="build refuses a declared type the query does not produce",
            command="build",
            column_metadata=_K002_COLUMN,
            query=_K002_QUERY,
            expected_fragment="error[K002]",
        ),
        ModelContractErrorE2ETestCase(
            description="plan refuses a primary key whose query can return NULL",
            command="plan",
            column_metadata=_K004_COLUMN,
            query=_K004_QUERY,
            expected_fragment="error[K004]",
        ),
        ModelContractErrorE2ETestCase(
            description="build refuses a primary key whose query can return NULL",
            command="build",
            column_metadata=_K004_COLUMN,
            query=_K004_QUERY,
            expected_fragment="error[K004]",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_contract_error_when_executing_then_the_command_stops_before_the_warehouse(
    test_case: ModelContractErrorE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="declared_keys_project",
        repo_files={
            "sqlbuild_project.toml": DECLARED_KEYS_PROJECT_TOML,
            "sql/models/orders.sql": dedent(
                f"""
                MODEL (description "Orders.",
                  materialized table,
                  columns (
                    order_id ({test_case.column_metadata}),
                  ),
                );

                {test_case.query}
                """
            ).strip()
            + "\n",
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", test_case.command),
        project_dir=project_dir,
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == 1, output
    assert test_case.expected_fragment in output
    assert "Model contracts  FAIL" in output
    assert not (project_dir / "declared_keys.duckdb").exists()
