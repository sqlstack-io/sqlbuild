from __future__ import annotations

import pytest

from sqlbuild.adapters.bigquery._helpers.table_layout import render_table_layout
from tests.unit.src.sqlbuild.adapters.bigquery._test_types import TableLayoutTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        TableLayoutTestCase(
            description="no layout",
            layout={},
            expected_clauses="",
        ),
        TableLayoutTestCase(
            description="partitioning, clustering and options",
            layout={
                "partition_by": "DATE(ordered_at)",
                "cluster_by": ["customer_id", "`region`"],
                "options": {"partition_expiration_days": 90, "require_partition_filter": False},
            },
            expected_clauses=(
                " PARTITION BY DATE(ordered_at) CLUSTER BY customer_id, `region` "
                "OPTIONS(partition_expiration_days = 90, require_partition_filter = FALSE)"
            ),
        ),
        TableLayoutTestCase(
            description="one clustering column written as a string",
            layout={"cluster_by": "customer_id"},
            expected_clauses=" CLUSTER BY customer_id",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_model_layout_when_rendering_then_bigquery_table_clauses_result(
    test_case: TableLayoutTestCase,
) -> None:
    assert render_table_layout(test_case.layout) == test_case.expected_clauses
