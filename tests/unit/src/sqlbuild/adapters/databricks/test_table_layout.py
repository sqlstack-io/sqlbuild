from __future__ import annotations

import pytest

from sqlbuild.adapters.databricks._helpers.table_layout import render_table_layout
from tests.unit.src.sqlbuild.adapters.databricks._test_types import TableLayoutTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        TableLayoutTestCase(
            description="no layout",
            layout={},
            expected_clauses="",
        ),
        TableLayoutTestCase(
            description="liquid clustering and properties of each kind",
            layout={
                "cluster_by": ["customer_id", "event_date"],
                "table_properties": {
                    "delta.enableChangeDataFeed": True,
                    "delta.logRetentionDuration": "interval 30 days",
                    "owner_team": "it's ours",
                    "priority": 3,
                },
            },
            expected_clauses=(
                " CLUSTER BY (customer_id, event_date) TBLPROPERTIES "
                "('delta.enableChangeDataFeed' = true, "
                "'delta.logRetentionDuration' = 'interval 30 days', "
                "'owner_team' = 'it\\'s ours', 'priority' = 3)"
            ),
        ),
        TableLayoutTestCase(
            description="partitioning by columns",
            layout={"partition_by": ["event_date"]},
            expected_clauses=" PARTITIONED BY (event_date)",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_model_layout_when_rendering_then_databricks_table_clauses_result(
    test_case: TableLayoutTestCase,
) -> None:
    assert render_table_layout(test_case.layout) == test_case.expected_clauses
