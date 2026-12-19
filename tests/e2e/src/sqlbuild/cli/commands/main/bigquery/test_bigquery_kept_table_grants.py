"""Real-warehouse e2e: a build that replaces a BigQuery table keeps the table's own IAM bindings."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.bigquery._test_types import (
    BigQueryKeptTableGrantsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.bigquery.helpers import (
    bigquery_table_role_members,
    build_bigquery_project_toml,
    cleanup_bigquery_dataset,
    fetch_bigquery_rows,
    grant_bigquery_table_role,
    layout_table_model,
    promotion_settings,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import build_unique_dataset_name

_ROLE: str = "roles/bigquery.dataViewer"
_INCREMENTAL: str = (
    "MODEL (description 'Orders.', materialized incremental, incremental_strategy append"
    "{migration});\n\n"
    "SELECT order_id, amount_cents FROM UNNEST([{rows}]) AS source\n"
)
_ROWS: str = (
    "STRUCT(1 AS order_id, 101 AS amount_cents), STRUCT(2 AS order_id, 102 AS amount_cents)"
)
_MODELS: Path = Path("sql") / "models"
_FIRST_LAYOUT: tuple[str, str] = ("DATE(ordered_at)", "customer_id")
_CHANGED_LAYOUT: tuple[str, str] = ("DATE(ordered_at)", "product_id")


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryKeptTableGrantsE2ETestCase(
            description="a forced migration renames the stage in and keeps the binding",
            promotion_mode="staged",
            first_models={
                "orders": _INCREMENTAL.format(migration="", rows=_ROWS),
                "orders_v2": _INCREMENTAL.format(
                    migration="", rows="STRUCT(9 AS order_id, 909 AS amount_cents)"
                ),
            },
            changed_models={
                "orders_v2": _INCREMENTAL.format(
                    migration=", migrate_from orders, migrate_force true", rows=_ROWS
                ),
            },
            removed_models=("orders",),
            table="orders_v2",
            expected_min_order_id=1,
        ),
        BigQueryKeptTableGrantsE2ETestCase(
            description="staged promotion: a changed clustering recreates the table and keeps it",
            promotion_mode="staged",
            first_models={"orders": layout_table_model(_FIRST_LAYOUT)},
            changed_models={"orders": layout_table_model(_CHANGED_LAYOUT, order_id=2)},
            removed_models=(),
            table="orders",
            expected_min_order_id=2,
        ),
        BigQueryKeptTableGrantsE2ETestCase(
            description="immediate promotion: a changed clustering recreates the table and keeps it",
            promotion_mode="immediate",
            first_models={"orders": layout_table_model(_FIRST_LAYOUT)},
            changed_models={"orders": layout_table_model(_CHANGED_LAYOUT, order_id=2)},
            removed_models=(),
            table="orders",
            expected_min_order_id=2,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_table_role_binding_when_a_build_replaces_the_table_then_the_binding_is_kept(
    tmp_path: Path, test_case: BigQueryKeptTableGrantsE2ETestCase
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_kept_grants")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_kept_grants",
        repo_files={
            "sqlbuild_project.toml": build_bigquery_project_toml(
                project_name="bigquery_kept_grants", dataset_name=dataset_name
            )
            + promotion_settings(test_case.promotion_mode),
            **{
                str(_MODELS / f"{name}.sql"): model
                for name, model in test_case.first_models.items()
            },
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        member: str = grant_bigquery_table_role(
            dataset_name=dataset_name, name=test_case.table, role=_ROLE
        )
        for name, model in test_case.changed_models.items():
            _ = (project_dir / _MODELS / f"{name}.sql").write_text(model, encoding="utf-8")
        for name in test_case.removed_models:
            (project_dir / _MODELS / f"{name}.sql").unlink()

        replaced: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert replaced.returncode == 0, replaced.stdout + replaced.stderr
        assert fetch_bigquery_rows(
            dataset_name=dataset_name,
            sql=(
                "SELECT MIN(order_id) FROM "
                + relation_name(dataset_name=dataset_name, name=test_case.table)
            ),
        ) == ((test_case.expected_min_order_id,),)
        assert member in bigquery_table_role_members(
            dataset_name=dataset_name, name=test_case.table, role=_ROLE
        )
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)
