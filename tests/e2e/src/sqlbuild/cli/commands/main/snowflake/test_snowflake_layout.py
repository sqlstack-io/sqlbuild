"""Real-warehouse e2e: a snowflake (...) layout block reaches the catalog, and a change waits for a full refresh."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.snowflake._test_types import (
    SnowflakeLayoutChangeE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.snowflake.helpers import (
    build_snowflake_project_toml,
    cleanup_snowflake_schema,
    fetch_snowflake_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import build_unique_schema_name


def _orders_model(cluster_by: str) -> str:
    return (
        "MODEL (description 'One row per order.',\n"
        "  materialized incremental,\n"
        "  incremental_strategy merge,\n"
        "  unique_key [order_id],\n"
        f"  snowflake (cluster_by [{cluster_by}]),\n"
        "  bigquery (cluster_by [customer_id]),\n"
        ");\n\n"
        "SELECT 1 AS order_id, 7 AS customer_id, 10 AS amount\n"
    )


def _clustering_key(schema_name: str) -> str:
    rows = fetch_snowflake_rows(
        schema_name=schema_name,
        sql=(
            "SELECT clustering_key FROM information_schema.tables "
            f"WHERE UPPER(table_schema) = UPPER('{schema_name}') AND UPPER(table_name) = 'ORDERS'"
        ),
    )
    return str(rows[0][0]).upper().replace(" ", "")


def _codes(plan: subprocess.CompletedProcess[str]) -> tuple[str, ...]:
    return tuple(
        sorted(filter(None, (row.get("code") for row in json.loads(plan.stdout)["warnings"])))
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeLayoutChangeE2ETestCase(
            description="a changed clustering key warns until a full refresh applies it",
            first_cluster_by="order_id",
            changed_cluster_by="customer_id",
            expected_first_key="LINEAR(ORDER_ID)",
            expected_warning_codes=("PHYSICAL_LAYOUT_PENDING", "TABLE_LAYOUT_BLOCKS"),
            expected_rebuilt_key="LINEAR(CUSTOMER_ID)",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_layout_block_when_building_then_catalog_shows_it_until_changed(
    tmp_path: Path, test_case: SnowflakeLayoutChangeE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_layout")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_layout",
        repo_files={
            "sqlbuild_project.toml": build_snowflake_project_toml(
                project_name="snowflake_layout", schema_name=schema_name
            ),
            "sql/models/orders.sql": _orders_model(test_case.first_cluster_by),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        first_key: str = _clustering_key(schema_name)
        (project_dir / "sql" / "models" / "orders.sql").write_text(
            _orders_model(test_case.changed_cluster_by), encoding="utf-8"
        )

        plan: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "plan", "--json"), project_dir=project_dir
        )
        rebuild: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", "--full-refresh"), project_dir=project_dir
        )

        assert (plan.returncode, rebuild.returncode) == (0, 0), (
            plan.stderr + rebuild.stdout + rebuild.stderr
        )
        assert first_key == test_case.expected_first_key
        assert _codes(plan) == test_case.expected_warning_codes
        assert _clustering_key(schema_name) == test_case.expected_rebuilt_key
    finally:
        cleanup_snowflake_schema(schema_name=schema_name)
