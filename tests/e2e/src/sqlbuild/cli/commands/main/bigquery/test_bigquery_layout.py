"""Real-warehouse e2e: a bigquery (...) layout block reaches the catalog; an incremental change keeps rows until a full refresh, and a table rebuild takes the new layout."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.bigquery._test_types import (
    BigQueryLayoutChangeE2ETestCase,
    BigQueryTableLayoutRebuildE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.bigquery.helpers import (
    bigquery_order_ids,
    bigquery_table_layout,
    build_bigquery_project_toml,
    cleanup_bigquery_dataset,
    layout_orders_model,
    layout_table_model,
    promotion_settings,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    plan_warning_codes,
    prepare_inline_project,
    run_sqb,
)
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import build_unique_dataset_name

_FIRST_LAYOUT: tuple[tuple[str, str, object], ...] = (
    ("customer_id", "NO", 1),
    ("ordered_at", "YES", None),
)


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryLayoutChangeE2ETestCase(
            description="a changed partitioning keeps the rows until a full refresh applies it",
            first_partition_by="DATE(ordered_at)",
            changed_partition_by="DATE(shipped_at)",
            expected_first_layout=(("customer_id", "NO", 1), ("ordered_at", "YES", None)),
            expected_warning_codes=("PHYSICAL_LAYOUT_PENDING", "TABLE_LAYOUT_BLOCKS"),
            expected_rebuilt_layout=(("customer_id", "NO", 1), ("shipped_at", "YES", None)),
            expected_kept_order_ids=(1, 2),
            expected_rebuilt_order_ids=(2,),
        ),
        BigQueryLayoutChangeE2ETestCase(
            description="immediate promotion: a full refresh drops and rebuilds the table",
            first_partition_by="DATE(ordered_at)",
            changed_partition_by="DATE(shipped_at)",
            expected_first_layout=(("customer_id", "NO", 1), ("ordered_at", "YES", None)),
            expected_warning_codes=("PHYSICAL_LAYOUT_PENDING", "TABLE_LAYOUT_BLOCKS"),
            expected_rebuilt_layout=(("customer_id", "NO", 1), ("shipped_at", "YES", None)),
            expected_kept_order_ids=(1, 2),
            expected_rebuilt_order_ids=(2,),
            promotion_mode="immediate",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_bigquery_layout_change_when_building_then_rows_kept_until_full_refresh(
    tmp_path: Path, test_case: BigQueryLayoutChangeE2ETestCase
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_layout")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_layout",
        repo_files={
            "sqlbuild_project.toml": build_bigquery_project_toml(
                project_name="bigquery_layout", dataset_name=dataset_name
            )
            + promotion_settings(test_case.promotion_mode),
            "sql/models/orders.sql": layout_orders_model(test_case.first_partition_by),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        first_layout: object = bigquery_table_layout(dataset_name)
        (project_dir / "sql" / "models" / "orders.sql").write_text(
            layout_orders_model(test_case.changed_partition_by, order_id=2), encoding="utf-8"
        )

        plan: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "plan", "--json"), project_dir=project_dir
        )
        kept: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        kept_layout: object = bigquery_table_layout(dataset_name)
        kept_order_ids: tuple[int, ...] = bigquery_order_ids(dataset_name)
        rebuild: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", "--full-refresh"), project_dir=project_dir
        )

        assert (plan.returncode, kept.returncode, rebuild.returncode) == (0, 0, 0), (
            plan.stderr + kept.stdout + kept.stderr + rebuild.stdout + rebuild.stderr
        )
        assert plan_warning_codes(plan.stdout) == test_case.expected_warning_codes
        assert (first_layout, kept_layout) == (test_case.expected_first_layout,) * 2
        assert kept_order_ids == test_case.expected_kept_order_ids
        assert bigquery_table_layout(dataset_name) == test_case.expected_rebuilt_layout
        assert bigquery_order_ids(dataset_name) == test_case.expected_rebuilt_order_ids
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryTableLayoutRebuildE2ETestCase(
            description="immediate promotion: a changed clustering rebuilds the table",
            promotion_mode="immediate",
            first_layout=("DATE(ordered_at)", "customer_id"),
            changed_layout=("DATE(ordered_at)", "product_id"),
            expected_first_layout=_FIRST_LAYOUT,
            expected_rebuilt_layout=(("ordered_at", "YES", None), ("product_id", "NO", 1)),
            expected_order_ids=(2,),
        ),
        BigQueryTableLayoutRebuildE2ETestCase(
            description="immediate promotion: a changed partitioning rebuilds the table",
            promotion_mode="immediate",
            first_layout=("DATE(ordered_at)", "customer_id"),
            changed_layout=("DATE(shipped_at)", "customer_id"),
            expected_first_layout=_FIRST_LAYOUT,
            expected_rebuilt_layout=(("customer_id", "NO", 1), ("shipped_at", "YES", None)),
            expected_order_ids=(2,),
        ),
        BigQueryTableLayoutRebuildE2ETestCase(
            description="staged promotion: a changed clustering rebuilds the table",
            promotion_mode="staged",
            first_layout=("DATE(ordered_at)", "customer_id"),
            changed_layout=("DATE(ordered_at)", "product_id"),
            expected_first_layout=_FIRST_LAYOUT,
            expected_rebuilt_layout=(("ordered_at", "YES", None), ("product_id", "NO", 1)),
            expected_order_ids=(2,),
        ),
        BigQueryTableLayoutRebuildE2ETestCase(
            description="staged promotion: a changed partitioning rebuilds the table",
            promotion_mode="staged",
            first_layout=("DATE(ordered_at)", "customer_id"),
            changed_layout=("DATE(shipped_at)", "customer_id"),
            expected_first_layout=_FIRST_LAYOUT,
            expected_rebuilt_layout=(("customer_id", "NO", 1), ("shipped_at", "YES", None)),
            expected_order_ids=(2,),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_bigquery_table_layout_change_when_rebuilding_then_the_table_takes_the_new_layout(
    tmp_path: Path, test_case: BigQueryTableLayoutRebuildE2ETestCase
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_table_layout")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_table_layout",
        repo_files={
            "sqlbuild_project.toml": build_bigquery_project_toml(
                project_name="bigquery_table_layout", dataset_name=dataset_name
            )
            + promotion_settings(test_case.promotion_mode),
            "sql/models/orders.sql": layout_table_model(test_case.first_layout),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        first_layout: object = bigquery_table_layout(dataset_name)
        (project_dir / "sql" / "models" / "orders.sql").write_text(
            layout_table_model(test_case.changed_layout, order_id=2), encoding="utf-8"
        )
        rebuild: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert (first.returncode, rebuild.returncode) == (0, 0), (
            first.stdout + first.stderr + rebuild.stdout + rebuild.stderr
        )
        assert first_layout == test_case.expected_first_layout
        assert bigquery_table_layout(dataset_name) == test_case.expected_rebuilt_layout
        assert bigquery_order_ids(dataset_name) == test_case.expected_order_ids
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)
