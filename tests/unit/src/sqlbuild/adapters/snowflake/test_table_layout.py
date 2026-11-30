from __future__ import annotations

import pytest

from sqlbuild.adapters.snowflake._helpers.table_layout import render_table_layout
from tests.unit.src.sqlbuild.adapters.snowflake._test_types import TableLayoutTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        TableLayoutTestCase(
            description="no layout",
            layout={},
            expected_clauses="",
        ),
        TableLayoutTestCase(
            description="clustering expressions and an option",
            layout={
                "cluster_by": ["to_date(ordered_at)", "customer_id"],
                "options": {"max_data_extension_time_in_days": 7},
            },
            expected_clauses=(
                " CLUSTER BY (to_date(ordered_at), customer_id) MAX_DATA_EXTENSION_TIME_IN_DAYS = 7"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_model_layout_when_rendering_then_snowflake_table_clauses_result(
    test_case: TableLayoutTestCase,
) -> None:
    assert render_table_layout(test_case.layout) == test_case.expected_clauses
