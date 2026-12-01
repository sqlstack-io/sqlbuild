"""Real-warehouse e2e: a databricks (...) layout block reaches the table; a change keeps rows until a full refresh."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.databricks._test_types import (
    DatabricksLayoutChangeE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.databricks.helpers import (
    build_databricks_project_toml,
    cleanup_databricks_schema,
    databricks_order_ids,
    databricks_table_layout,
    layout_orders_model,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    plan_warning_codes,
    prepare_inline_project,
    run_sqb,
)
from tests.integration.src.sqlbuild.adapters.databricks.helpers import build_unique_schema_name


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksLayoutChangeE2ETestCase(
            description="changed clustering columns keep the rows until a full refresh applies them",
            first_cluster_by="order_id",
            changed_cluster_by="customer_id",
            expected_first_layout=(("order_id",), "true"),
            expected_warning_codes=("PHYSICAL_LAYOUT_PENDING", "TABLE_LAYOUT_BLOCKS"),
            expected_rebuilt_layout=(("customer_id",), "true"),
            expected_kept_order_ids=(1, 2),
            expected_rebuilt_order_ids=(2,),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_databricks_layout_change_when_building_then_rows_kept_until_full_refresh(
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
            "sql/models/orders.sql": layout_orders_model(test_case.first_cluster_by),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        first_layout: object = databricks_table_layout(schema_name)
        (project_dir / "sql" / "models" / "orders.sql").write_text(
            layout_orders_model(test_case.changed_cluster_by, order_id=2), encoding="utf-8"
        )

        plan: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "plan", "--json"), project_dir=project_dir
        )
        kept: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        kept_layout: object = databricks_table_layout(schema_name)
        kept_order_ids: tuple[int, ...] = databricks_order_ids(schema_name)
        rebuild: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", "--full-refresh"), project_dir=project_dir
        )

        assert (plan.returncode, kept.returncode, rebuild.returncode) == (0, 0, 0), (
            plan.stderr + kept.stdout + kept.stderr + rebuild.stdout + rebuild.stderr
        )
        assert plan_warning_codes(plan.stdout) == test_case.expected_warning_codes
        assert (first_layout, kept_layout) == (test_case.expected_first_layout,) * 2
        assert kept_order_ids == test_case.expected_kept_order_ids
        assert databricks_table_layout(schema_name) == test_case.expected_rebuilt_layout
        assert databricks_order_ids(schema_name) == test_case.expected_rebuilt_order_ids
    finally:
        cleanup_databricks_schema(schema_name=schema_name)
