"""E2E coverage for a source table whose warehouse columns drift from its declaration."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    SourceColumnDriftE2ETestCase,
    UndeclaredSourceColumnsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    built_source_column_drift_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

_HELP: str = "= help: restore the columns in the warehouse, or remove them from the source's declared columns"
_S406_HELP: str = (
    "declare the columns in the source, for example with "
    "`sqb contract generate --from <target> --write`"
)


@pytest.mark.parametrize(
    "test_case",
    (
        SourceColumnDriftE2ETestCase(
            description="an enforced source that lost a declared column fails once with S401",
            alter_sql="ALTER TABLE raw.edge_orders DROP COLUMN label",
            expected_exit_code=1,
            expected_error_count=1,
            expected_fragments=(
                "error[S401]: source raw.edge_orders declares columns not found in "
                "warehouse: label",
                _HELP,
            ),
        ),
        SourceColumnDriftE2ETestCase(
            description="a source without a contract that lost a declared column fails with S401",
            alter_sql="ALTER TABLE raw.edge_order_notes DROP COLUMN note",
            expected_exit_code=1,
            expected_error_count=1,
            expected_fragments=(
                "error[S401]: source raw.edge_order_notes declares columns not found in "
                "warehouse: note",
                _HELP,
            ),
        ),
        SourceColumnDriftE2ETestCase(
            description="a binding error in a model that does not read the drifted source still shows",
            alter_sql=(
                "ALTER TABLE raw.edge_orders DROP COLUMN label; "
                "ALTER TABLE raw.edge_order_events DROP COLUMN channel"
            ),
            expected_exit_code=1,
            expected_error_count=2,
            expected_fragments=(
                "error[S401]: source raw.edge_orders declares columns not found in "
                f"warehouse: label {_HELP} error[B002]: Unknown column 'channel'",
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_built_source_when_warehouse_columns_change_then_next_build_reports_the_drift(
    test_case: SourceColumnDriftE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = built_source_column_drift_project(
        tmp_path=tmp_path, alter_sql=test_case.alter_sql
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    output: str = " ".join((result.stdout + result.stderr).split())
    assert result.returncode == test_case.expected_exit_code, output
    assert output.count("error[") == test_case.expected_error_count, output
    for fragment in test_case.expected_fragments:
        assert fragment in output, output


@pytest.mark.parametrize(
    "test_case",
    (
        UndeclaredSourceColumnsE2ETestCase(
            description="an enforced source that gained a column warns once and still builds",
            alter_sql="ALTER TABLE raw.edge_orders ADD COLUMN channel VARCHAR",
            select=(),
            expected_plan_warnings=(
                {
                    "severity": "warning",
                    "message": "source raw.edge_orders has 1 undeclared column: channel",
                    "code": "S406",
                    "help": _S406_HELP,
                },
            ),
        ),
        UndeclaredSourceColumnsE2ETestCase(
            description="an enforced source that gained two columns warns once, naming both",
            alter_sql=(
                "ALTER TABLE raw.edge_orders ADD COLUMN channel VARCHAR; "
                "ALTER TABLE raw.edge_orders ADD COLUMN phone VARCHAR"
            ),
            select=(),
            expected_plan_warnings=(
                {
                    "severity": "warning",
                    "message": "source raw.edge_orders has 2 undeclared columns: channel, phone",
                    "code": "S406",
                    "help": _S406_HELP,
                },
            ),
        ),
        UndeclaredSourceColumnsE2ETestCase(
            description="a source without a contract that gained a column does not warn",
            alter_sql="ALTER TABLE raw.edge_order_notes ADD COLUMN channel VARCHAR",
            select=(),
            expected_plan_warnings=(),
        ),
        UndeclaredSourceColumnsE2ETestCase(
            description="an enforced source read only by an unselected upstream model does not warn",
            alter_sql="ALTER TABLE raw.edge_orders ADD COLUMN channel VARCHAR",
            select=("--select", "order_row_labels"),
            expected_plan_warnings=(),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_built_source_when_warehouse_gains_columns_then_enforced_sources_warn_once(
    test_case: UndeclaredSourceColumnsE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = built_source_column_drift_project(
        tmp_path=tmp_path, alter_sql=test_case.alter_sql
    )
    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", "--json", *test_case.select), project_dir=project_dir
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", *test_case.select), project_dir=project_dir
    )

    output: str = " ".join((result.stdout + result.stderr).split())
    assert (plan.returncode, result.returncode) == (0, 0), plan.stderr + output
    assert json.loads(plan.stdout)["warnings"] == list(test_case.expected_plan_warnings)
    assert output.count("undeclared column") == len(test_case.expected_plan_warnings), output
    assert "✓ Completed successfully" in output, output
    for warning in test_case.expected_plan_warnings:
        assert warning["message"] in output, output
