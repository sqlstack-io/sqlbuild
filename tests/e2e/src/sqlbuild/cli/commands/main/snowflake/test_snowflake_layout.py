"""Real-warehouse e2e: a snowflake (...) layout block reaches the catalog; a change keeps rows until a full refresh."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.snowflake._test_types import (
    SnowflakeLayoutChangeE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.snowflake.helpers import (
    build_snowflake_project_toml,
    cleanup_snowflake_schema,
    layout_orders_model,
    snowflake_clustering_key,
    snowflake_order_ids,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    plan_warning_codes,
    prepare_inline_project,
    run_sqb,
)
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import build_unique_schema_name


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeLayoutChangeE2ETestCase(
            description="a changed clustering key keeps the rows until a full refresh applies it",
            first_cluster_by="order_id",
            changed_cluster_by="customer_id",
            expected_first_key="LINEAR(ORDER_ID)",
            expected_warning_codes=("PHYSICAL_LAYOUT_PENDING", "TABLE_LAYOUT_BLOCKS"),
            expected_rebuilt_key="LINEAR(CUSTOMER_ID)",
            expected_kept_order_ids=(1, 2),
            expected_rebuilt_order_ids=(2,),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_layout_change_when_building_then_rows_kept_until_full_refresh(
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
            "sql/models/orders.sql": layout_orders_model(test_case.first_cluster_by),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        first_key: str = snowflake_clustering_key(schema_name)
        (project_dir / "sql" / "models" / "orders.sql").write_text(
            layout_orders_model(test_case.changed_cluster_by, order_id=2), encoding="utf-8"
        )

        plan: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "plan", "--json"), project_dir=project_dir
        )
        kept: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        kept_key: str = snowflake_clustering_key(schema_name)
        kept_order_ids: tuple[int, ...] = snowflake_order_ids(schema_name)
        rebuild: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", "--full-refresh"), project_dir=project_dir
        )

        assert (plan.returncode, kept.returncode, rebuild.returncode) == (0, 0, 0), (
            plan.stderr + kept.stdout + kept.stderr + rebuild.stdout + rebuild.stderr
        )
        assert plan_warning_codes(plan.stdout) == test_case.expected_warning_codes
        assert (first_key, kept_key) == (test_case.expected_first_key,) * 2
        assert kept_order_ids == test_case.expected_kept_order_ids
        assert snowflake_clustering_key(schema_name) == test_case.expected_rebuilt_key
        assert snowflake_order_ids(schema_name) == test_case.expected_rebuilt_order_ids
    finally:
        cleanup_snowflake_schema(schema_name=schema_name)
