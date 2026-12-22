"""E2E coverage: a DuckDB target plans and builds a model whose layout blocks are for other warehouses."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.plan._test_types import LayoutBlocksPlanE2ETestCase
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_PROJECT: str = 'name = "orders"\nadapter = "duckdb"\n\n[connection]\ndatabase = "orders.duckdb"\n'
_EVERY_BLOCK: str = (
    "  clickhouse (engine 'ReplacingMergeTree(version)', order_by [order_id]),\n"
    "  bigquery (partition_by 'DATE(ordered_at)', cluster_by [customer_id],\n"
    "    options (partition_expiration_days 90)),\n"
    "  snowflake (cluster_by ['to_date(ordered_at)', customer_id]),\n"
    "  databricks (cluster_by [customer_id], table_properties (delta.enableChangeDataFeed true)),\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        LayoutBlocksPlanE2ETestCase(
            description="every other warehouse's block",
            header_lines=_EVERY_BLOCK,
            expected_plan_exit_code=0,
            expected_plan_fragment=(
                "applies no table layout; bigquery (...), clickhouse (...), "
                "databricks (...), snowflake (...) are for other adapters and not applied"
            ),
            expected_build_exit_code=0,
        ),
        LayoutBlocksPlanE2ETestCase(
            description="a flat ClickHouse key is an unsupported MODEL key",
            header_lines="  order_by [order_id],\n",
            expected_plan_exit_code=1,
            expected_plan_fragment="has unsupported keys: order_by",
            expected_build_exit_code=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_layout_blocks_when_planning_on_duckdb_then_none_applies_and_the_plan_says_so(
    tmp_path: Path, test_case: LayoutBlocksPlanE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="orders",
        repo_files={
            "sqlbuild_project.toml": _PROJECT,
            "sql/models/orders.sql": (
                "MODEL (description 'One row per order.',\n"
                "  materialized table,\n"
                f"{test_case.header_lines}"
                ");\n\n"
                "SELECT 1 AS order_id, 7 AS customer_id, TIMESTAMP '2026-01-05 08:00:00' AS ordered_at\n"
            ),
        },
    )

    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan"), project_dir=project_dir
    )
    build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    plan_output: str = plan.stdout + plan.stderr
    assert plan.returncode == test_case.expected_plan_exit_code, plan_output
    assert test_case.expected_plan_fragment in " ".join(plan_output.split()), plan_output
    assert build.returncode == test_case.expected_build_exit_code, build.stdout + build.stderr
