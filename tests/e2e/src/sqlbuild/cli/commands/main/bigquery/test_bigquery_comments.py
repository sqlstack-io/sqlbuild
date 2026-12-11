"""Real-warehouse e2e: a BigQuery build writes descriptions as table and column descriptions and follows an edit."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.bigquery._test_types import (
    BigQueryWarehouseCommentsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.bigquery.helpers import (
    bigquery_relation_comments,
    build_bigquery_project_toml,
    cleanup_bigquery_dataset,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    build_succeeds,
    commented_incremental_sql,
    comments_project,
)
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import build_unique_dataset_name


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryWarehouseCommentsE2ETestCase(
            description="a seed, view, table and kept incremental, then edits that rebuild a table and drop a column comment",
            edited_description="Orders, appended.",
            expected_created={
                "orders_raw": "Raw orders.",
                "orders_raw.id": "Order id.",
                "orders_view": "Orders as a view.",
                "orders_view.id": "View id.",
                "orders_table": "Orders as a table.",
                "orders_incremental": "Orders kept incrementally.",
                "orders_incremental.id": "Incremental id.",
                "orders_incremental.amount": "Amount in cents.",
            },
            expected_edited={
                "orders_raw": "Raw orders.",
                "orders_raw.id": "Order id.",
                "orders_view": "Orders as a view.",
                "orders_view.id": "View id.",
                "orders_table": "Orders, rebuilt.",
                "orders_incremental": "Orders, appended.",
                "orders_incremental.amount": "Amount in cents.",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_bigquery_models_when_descriptions_change_then_comments_follow(
    test_case: BigQueryWarehouseCommentsE2ETestCase, tmp_path: Path
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_comments")
    project_dir: Path = comments_project(
        tmp_path,
        "",
        build_bigquery_project_toml(project_name="comments_project", dataset_name=dataset_name),
    )
    try:
        build_succeeds(project_dir)
        created: dict[str, object] = bigquery_relation_comments(dataset_name)
        (project_dir / "sql/models/orders_incremental.sql").write_text(
            commented_incremental_sql(test_case.edited_description, "")
        )
        (project_dir / "sql/models/orders_table.sql").write_text(
            'MODEL (description "Orders, rebuilt.", materialized table);\n\n'
            'SELECT id, amount FROM __seed("orders_raw")\n'
        )
        build_succeeds(project_dir)

        assert created == test_case.expected_created
        assert bigquery_relation_comments(dataset_name) == test_case.expected_edited
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)
