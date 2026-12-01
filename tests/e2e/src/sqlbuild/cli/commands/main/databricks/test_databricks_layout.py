"""Real-warehouse e2e: a databricks (...) layout block reaches the table, and a change waits for a full refresh."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.databricks._test_types import (
    DatabricksLayoutChangeE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.databricks.helpers import (
    build_databricks_project_toml,
    cleanup_databricks_schema,
    fetch_databricks_rows,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.databricks.helpers import build_unique_schema_name

# DESCRIBE DETAIL's clusteringColumns, after format, id, name, description, location, createdAt,
# lastModified and partitionColumns.
_CLUSTERING_COLUMNS: int = 8


def _orders_model(cluster_by: str) -> str:
    return (
        "MODEL (description 'One row per order.',\n"
        "  materialized incremental,\n"
        "  incremental_strategy merge,\n"
        "  unique_key [order_id],\n"
        f"  databricks (cluster_by [{cluster_by}],\n"
        "    table_properties (delta.enableChangeDataFeed true)),\n"
        "  clickhouse (order_by [order_id]),\n"
        ");\n\n"
        "SELECT 1 AS order_id, 7 AS customer_id, 10 AS amount\n"
    )


def _layout(schema_name: str) -> tuple[tuple[str, ...], str]:
    target: str = relation_name(schema_name=schema_name, name="orders")
    detail = fetch_databricks_rows(schema_name=schema_name, sql=f"DESCRIBE DETAIL {target}")
    properties = fetch_databricks_rows(
        schema_name=schema_name,
        sql=f"SHOW TBLPROPERTIES {target} ('delta.enableChangeDataFeed')",
    )
    columns: tuple[str, ...] = tuple(str(name) for name in detail[0][_CLUSTERING_COLUMNS])
    return columns, str(properties[0][1])


def _codes(plan: subprocess.CompletedProcess[str]) -> tuple[str, ...]:
    return tuple(
        sorted(filter(None, (row.get("code") for row in json.loads(plan.stdout)["warnings"])))
    )


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksLayoutChangeE2ETestCase(
            description="changed clustering columns warn until a full refresh applies them",
            first_cluster_by="order_id",
            changed_cluster_by="customer_id",
            expected_first_layout=(("order_id",), "true"),
            expected_warning_codes=("PHYSICAL_LAYOUT_PENDING", "TABLE_LAYOUT_BLOCKS"),
            expected_rebuilt_layout=(("customer_id",), "true"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_databricks_layout_block_when_building_then_table_shows_it_until_changed(
    tmp_path: Path, test_case: DatabricksLayoutChangeE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_layout")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="databricks_layout",
        repo_files={
            "sqlbuild_project.toml": build_databricks_project_toml(
                project_name="databricks_layout", schema_name=schema_name
            ),
            "sql/models/orders.sql": _orders_model(test_case.first_cluster_by),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        first_layout = _layout(schema_name)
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
        assert first_layout == test_case.expected_first_layout
        assert _codes(plan) == test_case.expected_warning_codes
        assert _layout(schema_name) == test_case.expected_rebuilt_layout
    finally:
        cleanup_databricks_schema(schema_name=schema_name)
