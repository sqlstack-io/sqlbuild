"""E2E coverage for enforced contracts on BigQuery views."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.bigquery._test_types import (
    BigQueryViewContractE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.bigquery.helpers import (
    build_bigquery_project_toml,
    cleanup_bigquery_dataset,
    execute_bigquery_sql,
    fetch_bigquery_rows,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import (
    build_bigquery_connection_config,
    build_unique_dataset_name,
)


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryViewContractE2ETestCase(
            description="a view with an undeclared column fails, names it and blocks downstream",
            declared_columns="id (type INT64)",
            expected_return_code=1,
            expected_output="runtime contract has extra columns: status (view already created)",
            expected_downstream_tables=0,
        ),
        BigQueryViewContractE2ETestCase(
            description="a view with exactly the declared columns builds downstream",
            declared_columns="id (type INT64), status (type STRING)",
            expected_return_code=0,
            expected_output="PASS=2",
            expected_downstream_tables=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_enforced_contract_on_bigquery_view_when_building_then_runtime_columns_are_checked(
    tmp_path: Path,
    test_case: BigQueryViewContractE2ETestCase,
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_view_contract")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_view_contract",
        repo_files={
            "sqlbuild_project.toml": build_bigquery_project_toml(
                project_name="bigquery_view_contract", dataset_name=dataset_name
            ),
            "sql/sources/raw.yml": (
                "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
                f"    schema: {dataset_name}\n    table: raw_orders\n"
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
    try:
        execute_bigquery_sql(
            dataset_name=dataset_name,
            sql=(
                f"CREATE OR REPLACE TABLE {relation_name(dataset_name=dataset_name, name='raw_orders')} "
                "AS SELECT 1 AS id, 'extra' AS status"
            ),
        )

        result: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        output: str = result.stdout + result.stderr
        assert result.returncode == test_case.expected_return_code, output
        assert test_case.expected_output in output, output
        project_name: str = str(build_bigquery_connection_config(schema=dataset_name)["project"])
        assert fetch_bigquery_rows(
            dataset_name=dataset_name,
            sql=(
                f"SELECT COUNT(*) FROM `{project_name}.{dataset_name}.INFORMATION_SCHEMA.TABLES` "
                "WHERE table_name = 'order_ids'"
            ),
        ) == ((test_case.expected_downstream_tables,),)
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)
