from __future__ import annotations

import pytest

from sqlbuild.adapters.databricks._helpers.rebuilt_rows import rebuilt_rows
from tests.unit.src.sqlbuild.adapters.databricks._test_types import DatabricksRebuiltRowsTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksRebuiltRowsTestCase(
            description="comment commits above the full write keep its row count",
            operations=("CHANGE COLUMNS", "CHANGE COLUMN", "SET TBLPROPERTIES"),
            expected_rows=5,
        ),
        DatabricksRebuiltRowsTestCase(
            description="a write above the full write hides it",
            operations=("WRITE",),
            expected_rows=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_delta_history_when_reading_rebuilt_rows_then_comments_are_skipped(
    test_case: DatabricksRebuiltRowsTestCase,
) -> None:
    rows: list[tuple[str, dict[str, str]]] = [
        *((operation, {}) for operation in test_case.operations),
        ("CREATE TABLE AS SELECT", {"numOutputRows": "5"}),
    ]

    assert (
        rebuilt_rows(columns=("operation", "operationMetrics"), rows=rows, count_rows=lambda: None)
        == test_case.expected_rows
    )
