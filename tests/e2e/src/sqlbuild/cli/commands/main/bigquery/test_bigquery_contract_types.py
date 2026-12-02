"""E2E coverage for runtime type checks of enforced BigQuery table and snapshot contracts."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.bigquery._test_types import (
    BigQueryContractTypesE2ETestCase,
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

SNAPSHOT: str = (
    "snapshot, unique_key [order_id], snapshot_strategy timestamp, updated_at ordered_at"
)


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryContractTypesE2ETestCase(
            description="a table declaring a parameterized numeric the catalog lists bare builds",
            materialization="table",
            declared_columns="order_id (type INT64), amount (type NUMERIC(38,9)), "
            "ordered_at (type TIMESTAMP)",
            expected_return_code=0,
            expected_output="PASS=2",
            expected_downstream_tables=1,
        ),
        BigQueryContractTypesE2ETestCase(
            description="a snapshot declaring a parameterized numeric the catalog lists bare builds",
            materialization=SNAPSHOT,
            declared_columns="order_id (type INT64), amount (type NUMERIC(38,9)), "
            "ordered_at (type TIMESTAMP)",
            expected_return_code=0,
            expected_output="PASS=2",
            expected_downstream_tables=1,
        ),
        BigQueryContractTypesE2ETestCase(
            description="a snapshot declaring DATETIME over a TIMESTAMP fails with K010",
            materialization=SNAPSHOT,
            declared_columns="order_id (type INT64), amount (type NUMERIC(38,9)), "
            "ordered_at (type DATETIME)",
            expected_return_code=1,
            expected_output=(
                "[K010] model 'orders' runtime contract column 'ordered_at' has type TIMESTAMP "
                "but contract declares DATETIME"
            ),
            expected_downstream_tables=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_enforced_bigquery_contract_when_building_then_listed_types_match_as_compiled(
    tmp_path: Path,
    test_case: BigQueryContractTypesE2ETestCase,
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_contract_types")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_contract_types",
        repo_files={
            "sqlbuild_project.toml": build_bigquery_project_toml(
                project_name="bigquery_contract_types", dataset_name=dataset_name
            ),
            "sql/sources/raw.yml": (
                "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
                f"    schema: {dataset_name}\n    table: raw_orders\n"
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
    try:
        execute_bigquery_sql(
            dataset_name=dataset_name,
            sql=(
                f"CREATE OR REPLACE TABLE {relation_name(dataset_name=dataset_name, name='raw_orders')} "
                "AS SELECT 1 AS order_id, NUMERIC '1.5' AS amount, "
                "TIMESTAMP '2026-01-02 03:04:05+00' AS ordered_at"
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
