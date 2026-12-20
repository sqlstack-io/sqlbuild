"""E2E coverage for a source table whose warehouse columns drift from its declaration."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    SourceColumnDriftE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    execute_duckdb,
    prepare_inline_project,
    run_sqb,
)

_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/source_column_drift"
_FIXTURE_FILES: tuple[str, ...] = (
    "sql/sources/raw.yml",
    "sql/models/order_labels.sql",
    "sql/models/order_notes.sql",
    "sql/models/order_events.sql",
    "sql/models/order_rows.sql",
    "sql/models/order_row_labels.sql",
)
_DATABASE: str = "warehouse.duckdb"
_RAW_TABLES: str = (
    "CREATE SCHEMA raw; "
    "CREATE TABLE raw.edge_orders (order_id BIGINT, label VARCHAR); "
    "INSERT INTO raw.edge_orders VALUES (1, 'gift'); "
    "CREATE TABLE raw.edge_order_notes (order_id BIGINT, note VARCHAR); "
    "INSERT INTO raw.edge_order_notes VALUES (1, 'leave at door'); "
    "CREATE TABLE raw.edge_order_events (order_id BIGINT, channel VARCHAR); "
    "INSERT INTO raw.edge_order_events VALUES (1, 'web')"
)
_HELP: str = "= help: restore the columns in the warehouse, or remove them from the source's declared columns"


def _undeclared_warning(columns: str) -> dict[str, str]:
    return {
        "severity": "warning",
        "code": "S406",
        "message": f"source raw.edge_orders has {columns}",
        "help": "declare the columns in the source, for example with "
        "`sqb contract generate --from <target> --write`",
    }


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
        SourceColumnDriftE2ETestCase(
            description="an enforced source that gained a column warns with S406 and still builds",
            alter_sql="ALTER TABLE raw.edge_orders ADD COLUMN channel VARCHAR",
            expected_exit_code=0,
            expected_error_count=0,
            expected_fragments=(
                "source raw.edge_orders has 1 undeclared column: channel",
                "✓ Completed successfully",
            ),
            expected_plan_warnings=(_undeclared_warning("1 undeclared column: channel"),),
        ),
        SourceColumnDriftE2ETestCase(
            description="an enforced source that gained two columns warns once, naming both",
            alter_sql=(
                "ALTER TABLE raw.edge_orders ADD COLUMN channel VARCHAR; "
                "ALTER TABLE raw.edge_orders ADD COLUMN phone VARCHAR"
            ),
            expected_exit_code=0,
            expected_error_count=0,
            expected_fragments=(
                "source raw.edge_orders has 2 undeclared columns: channel, phone",
                "✓ Completed successfully",
            ),
            expected_plan_warnings=(_undeclared_warning("2 undeclared columns: channel, phone"),),
        ),
        SourceColumnDriftE2ETestCase(
            description="a source without a contract that gained a column builds without a warning",
            alter_sql="ALTER TABLE raw.edge_order_notes ADD COLUMN channel VARCHAR",
            expected_exit_code=0,
            expected_error_count=0,
            expected_fragments=("✓ Completed successfully",),
        ),
        SourceColumnDriftE2ETestCase(
            description="an enforced source read only by an unselected upstream model does not warn",
            alter_sql="ALTER TABLE raw.edge_orders ADD COLUMN channel VARCHAR",
            expected_exit_code=0,
            expected_error_count=0,
            expected_fragments=("✓ Completed successfully",),
            select=("--select", "order_row_labels"),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_built_source_when_warehouse_columns_change_then_next_build_reports_the_drift(
    test_case: SourceColumnDriftE2ETestCase, tmp_path: Path
) -> None:
    files: dict[str, str] = {
        relative: (_FIXTURE / relative).read_text(encoding="utf-8") for relative in _FIXTURE_FILES
    }
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="source_column_drift",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "source_column_drift"\nadapter = "duckdb"\n\n'
                f'[connection]\ndatabase = "{_DATABASE}"\n'
            ),
            **files,
        },
    )
    execute_duckdb(db_path=project_dir / _DATABASE, sql=_RAW_TABLES)
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr

    execute_duckdb(db_path=project_dir / _DATABASE, sql=test_case.alter_sql)
    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", "--json", *test_case.select), project_dir=project_dir
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", *test_case.select), project_dir=project_dir
    )

    output: str = " ".join((result.stdout + result.stderr).split())
    assert result.returncode == test_case.expected_exit_code, output
    assert output.count("error[") == test_case.expected_error_count, output
    for fragment in test_case.expected_fragments:
        assert fragment in output, output
    assert output.count("undeclared column") == len(test_case.expected_plan_warnings), output
    if test_case.expected_exit_code == 0:
        assert plan.returncode == 0, plan.stdout + plan.stderr
        warnings: list[dict[str, str]] = json.loads(plan.stdout)["warnings"]
        assert [warning for warning in warnings if warning.get("code") == "S406"] == list(
            test_case.expected_plan_warnings
        ), plan.stdout
