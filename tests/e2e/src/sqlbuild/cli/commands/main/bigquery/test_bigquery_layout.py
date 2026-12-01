"""Real-warehouse e2e: a bigquery (...) layout block reaches the catalog, and a change waits for a full refresh."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.bigquery._test_types import (
    BigQueryLayoutChangeE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.bigquery.helpers import (
    build_bigquery_project_toml,
    cleanup_bigquery_dataset,
    fetch_bigquery_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import build_unique_dataset_name


def _orders_model(partition_by: str) -> str:
    return (
        "MODEL (description 'One row per order.',\n"
        "  materialized incremental,\n"
        "  incremental_strategy merge,\n"
        "  unique_key [order_id],\n"
        f"  bigquery (partition_by '{partition_by}', cluster_by [customer_id],\n"
        "    options (require_partition_filter false)),\n"
        "  snowflake (cluster_by [order_id]),\n"
        ");\n\n"
        "SELECT 1 AS order_id, 7 AS customer_id, TIMESTAMP '2026-01-05 08:00:00' AS ordered_at,\n"
        "  TIMESTAMP '2026-01-07 08:00:00' AS shipped_at\n"
    )


def _layout(dataset_name: str) -> tuple[tuple[str, str, object], ...]:
    rows = fetch_bigquery_rows(
        dataset_name=dataset_name,
        sql=(
            "SELECT column_name, is_partitioning_column, clustering_ordinal_position "
            f"FROM {dataset_name}.INFORMATION_SCHEMA.COLUMNS WHERE table_name = 'orders' "
            "AND (is_partitioning_column = 'YES' OR clustering_ordinal_position IS NOT NULL) "
            "ORDER BY column_name"
        ),
    )
    return tuple((str(name), str(partitioning), position) for name, partitioning, position in rows)


def _codes(plan: subprocess.CompletedProcess[str]) -> tuple[str, ...]:
    return tuple(
        sorted(filter(None, (row.get("code") for row in json.loads(plan.stdout)["warnings"])))
    )


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryLayoutChangeE2ETestCase(
            description="a changed partitioning warns until a full refresh applies it",
            first_partition_by="DATE(ordered_at)",
            changed_partition_by="DATE(shipped_at)",
            expected_first_layout=(("customer_id", "NO", 1), ("ordered_at", "YES", None)),
            expected_warning_codes=("PHYSICAL_LAYOUT_PENDING", "TABLE_LAYOUT_BLOCKS"),
            expected_rebuilt_layout=(("customer_id", "NO", 1), ("shipped_at", "YES", None)),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_bigquery_layout_block_when_building_then_catalog_shows_it_until_changed(
    tmp_path: Path, test_case: BigQueryLayoutChangeE2ETestCase
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_layout")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_layout",
        repo_files={
            "sqlbuild_project.toml": build_bigquery_project_toml(
                project_name="bigquery_layout", dataset_name=dataset_name
            ),
            "sql/models/orders.sql": _orders_model(test_case.first_partition_by),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        first_layout = _layout(dataset_name)
        (project_dir / "sql" / "models" / "orders.sql").write_text(
            _orders_model(test_case.changed_partition_by), encoding="utf-8"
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
        assert _layout(dataset_name) == test_case.expected_rebuilt_layout
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)
