"""E2E coverage for runtime type checks of enforced table and snapshot contracts on DuckDB."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    TableContractTypesE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

SYNONYM_COLUMNS: str = "order_id (type INT8), amount (type DECIMAL), ordered_at (type DATETIME)"
SOURCE_SQL: str = (
    "SELECT 1::BIGINT AS order_id, 1.5::{amount_type} AS amount, "
    "TIMESTAMP '2026-01-02 03:04:05' AS ordered_at"
)
SNAPSHOT: str = (
    "snapshot, unique_key [order_id], snapshot_strategy timestamp, updated_at ordered_at"
)


@pytest.mark.parametrize(
    "test_case",
    (
        TableContractTypesE2ETestCase(
            description="a table declaring synonyms of the listed types builds downstream",
            materialization="table",
            declared_columns=SYNONYM_COLUMNS,
            source_sql=SOURCE_SQL.format(amount_type="DECIMAL(18,3)"),
            expected_returncode=0,
            expected_output="PASS=2",
            expected_downstream_tables=1,
        ),
        TableContractTypesE2ETestCase(
            description="a snapshot declaring synonyms of the listed types builds downstream",
            materialization=SNAPSHOT,
            declared_columns=SYNONYM_COLUMNS,
            source_sql=SOURCE_SQL.format(amount_type="DECIMAL(18,3)"),
            expected_returncode=0,
            expected_output="PASS=2",
            expected_downstream_tables=1,
        ),
        TableContractTypesE2ETestCase(
            description="a snapshot listing a decimal of another precision fails with K010",
            materialization=SNAPSHOT,
            declared_columns=SYNONYM_COLUMNS,
            source_sql=SOURCE_SQL.format(amount_type="DECIMAL(12,2)"),
            expected_returncode=1,
            expected_output=(
                "[K010] model 'orders' runtime contract column 'amount' has type DECIMAL(12,2) "
                "but contract declares DECIMAL"
            ),
            expected_downstream_tables=0,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_enforced_contract_when_building_then_listed_types_match_as_compile_sees_them(
    test_case: TableContractTypesE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="table_contract_types",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "table_contract_types"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "warehouse.duckdb"\n'
            ),
            "sql/sources/raw.yml": (
                "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
                "    schema: main\n    table: raw_orders\n"
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Test model orders.',\n"
                f"  materialized {test_case.materialization},\n"
                "  contract enforced,\n"
                f"  columns ({test_case.declared_columns}),\n"
                ");\n\n"
                'SELECT * FROM __source("raw_orders")\n'
            ),
            "sql/models/order_ids.sql": (
                "MODEL (description 'Test model order_ids.', materialized table);\n\n"
                'SELECT order_id FROM __ref("orders")\n'
            ),
        },
    )
    execute_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=f"CREATE TABLE main.raw_orders AS {test_case.source_sql}",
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
