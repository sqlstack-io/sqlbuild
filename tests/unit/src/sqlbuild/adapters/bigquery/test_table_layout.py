from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.bigquery._helpers.table_layout import render_table_layout
from tests.unit.src.sqlbuild.adapters.bigquery._test_types import (
    TableLayoutReplaceTestCase,
    TableLayoutTestCase,
)
from tests.unit.src.sqlbuild.adapters.bigquery.helpers import (
    FakeBigQueryFirstQueryFailingClient,
    create_orders_table,
    refusing_bigquery_client,
)

_REFUSAL: str = (
    "Cannot replace a table with a different partitioning spec. Instead, DROP the table, and "
    "then recreate it."
)


_CREATE: str = (
    "CREATE OR REPLACE TABLE `shop.sales.orders` CLUSTER BY product_id AS SELECT 1 AS order_id"
)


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


@pytest.mark.parametrize(
    "test_case",
    [
        TableLayoutReplaceTestCase(
            description="a refused layout change drops the table and creates it again",
            error_message=_REFUSAL,
            expected_statements=(
                _CREATE,
                "DROP TABLE IF EXISTS `shop.sales.orders`",
                "DROP VIEW IF EXISTS `shop.sales.orders`",
                _CREATE,
            ),
            expected_error=None,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_bigquery_refusing_a_layout_change_when_creating_a_table_then_it_is_rebuilt(
    test_case: TableLayoutReplaceTestCase,
) -> None:
    client: FakeBigQueryFirstQueryFailingClient = refusing_bigquery_client(test_case.error_message)

    create_orders_table(client)

    assert tuple(sql for sql, _ in client.queries) == test_case.expected_statements


@pytest.mark.parametrize(
    "test_case",
    [
        TableLayoutReplaceTestCase(
            description="any other failure is raised and drops nothing",
            error_message="Division by zero: 1 / 0",
            expected_statements=(_CREATE,),
            expected_error="Division by zero",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_another_bigquery_failure_when_creating_a_table_then_it_is_raised_and_nothing_dropped(
    test_case: TableLayoutReplaceTestCase,
) -> None:
    client: FakeBigQueryFirstQueryFailingClient = refusing_bigquery_client(test_case.error_message)

    with pytest.raises(AdapterUserError, match=str(test_case.expected_error)):
        create_orders_table(client)

    assert tuple(sql for sql, _ in client.queries) == test_case.expected_statements
