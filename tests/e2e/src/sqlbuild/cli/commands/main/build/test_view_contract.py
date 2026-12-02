"""E2E coverage for enforced contracts on views."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import ViewContractE2ETestCase
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)


@pytest.mark.parametrize(
    "test_case",
    (
        ViewContractE2ETestCase(
            description="a view with an undeclared column fails, names it and blocks downstream",
            declared_columns="id (type INTEGER)",
            expected_returncode=1,
            expected_output="runtime contract has extra columns: status (view already created)",
            expected_downstream_tables=0,
        ),
        ViewContractE2ETestCase(
            description="a view with exactly the declared columns builds downstream",
            declared_columns="id (type INTEGER), status (type VARCHAR)",
            expected_returncode=0,
            expected_output="PASS=2",
            expected_downstream_tables=1,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_enforced_contract_on_view_when_building_then_runtime_columns_are_checked(
    test_case: ViewContractE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="view_contract",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "view_contract"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "warehouse.duckdb"\n'
            ),
            "sql/sources/raw.yml": (
                "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
                "    schema: main\n    table: raw_orders\n"
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Test model orders.',\n"
                "  materialized view,\n"
                "  contract enforced,\n"
                f"  columns ({test_case.declared_columns}),\n"
                ");\n\n"
                'SELECT * FROM __source("raw_orders")\n'
            ),
            "sql/models/order_ids.sql": (
                "MODEL (description 'Test model order_ids.', materialized table);\n\n"
                'SELECT id FROM __ref("orders")\n'
            ),
        },
    )
    execute_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql="CREATE TABLE main.raw_orders AS SELECT 1 AS id, 'extra' AS status",
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_returncode, output
    assert test_case.expected_output in output, output
    assert query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql="SELECT COUNT(*) FROM information_schema.tables WHERE table_name = 'order_ids'",
    ) == [(test_case.expected_downstream_tables,)]
