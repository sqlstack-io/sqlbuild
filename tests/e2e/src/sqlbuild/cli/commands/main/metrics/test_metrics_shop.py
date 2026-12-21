"""The shop's semantics in MODEL headers answer as plain SQL over its seeds does.

`benchmarks/duckshop/edge_cases/semantic_shop` holds a web and store shop: orders with ship-to and
bill-to addresses, order lines, refunds, web sessions, and customers whose plan changes over time,
kept as a snapshot. Each case asks `sqb metrics query` and checks its rows against SQL written by
hand over the raw seeds, and the `sales` export is checked against the view those cases check.
"""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.metrics._test_types import MetricsShopTestCase
from tests.e2e.src.sqlbuild.cli.commands.main.metrics.helpers import (
    comparable,
    parquet_rows,
    run_metrics,
    shop_rows,
)

_PAID: str = "status <> 'cancelled'"


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsShopTestCase(
            description="revenue and orders by month and channel",
            query=(
                "--metrics",
                "orders.revenue,orders.order_count",
                "--group-by",
                "metric_time__month,orders__channel",
            ),
            expected_sql=(
                "SELECT date_trunc('month', ordered_at), channel, sum(net_amount), "
                f"count(DISTINCT order_id) FROM marts.raw_orders WHERE {_PAID} GROUP BY ALL"
            ),
        ),
        MetricsShopTestCase(
            description="revenue by the plan each customer had when ordering, from the snapshot",
            query=("--metrics", "orders.revenue", "--group-by", "customer_plans__plan_tier"),
            expected_sql=(
                "SELECT p.plan_tier, sum(o.net_amount) FROM marts.raw_orders AS o "
                "LEFT JOIN marts.raw_customer_plans AS p ON p.customer_id = o.customer_id "
                "AND o.ordered_at >= p.valid_from "
                "AND (p.valid_to IS NULL OR o.ordered_at < p.valid_to) "
                f"WHERE o.{_PAID} GROUP BY ALL"
            ),
        ),
        MetricsShopTestCase(
            description="revenue by shipping country, through a named foreign key to addresses",
            query=("--metrics", "orders.revenue", "--group-by", "ship_to__country"),
            expected_sql=(
                "SELECT a.country, sum(o.net_amount) FROM marts.raw_orders AS o "
                "LEFT JOIN marts.raw_addresses AS a ON a.address_id = o.ship_address_id "
                f"WHERE o.{_PAID} GROUP BY ALL"
            ),
        ),
        MetricsShopTestCase(
            description=(
                "revenue to date by month is the running total on each month's first day, "
                "for every month of the time spine from the first order on"
            ),
            query=("--metrics", "orders.revenue_to_date", "--group-by", "metric_time__month"),
            expected_sql=(
                "SELECT CAST(d.date_day AS TIMESTAMP), sum(o.net_amount) "
                "FROM (SELECT CAST(range AS DATE) AS date_day "
                "FROM range(DATE '2023-01-01', DATE '2027-01-01', INTERVAL 1 DAY)) AS d "
                "JOIN marts.raw_orders AS o "
                "ON CAST(o.ordered_at AS DATE) <= d.date_day "
                f"WHERE day(d.date_day) = 1 AND o.{_PAID} GROUP BY ALL"
            ),
        ),
        MetricsShopTestCase(
            description="the sales view's revenue by channel leaves employees out by default",
            query=(
                "--view",
                "sales",
                "--metrics",
                "orders.revenue",
                "--group-by",
                "orders__channel",
            ),
            expected_sql=(
                "SELECT o.channel, sum(o.net_amount) FROM marts.raw_orders AS o "
                "JOIN marts.raw_customers AS c ON c.customer_id = o.customer_id "
                f"WHERE o.{_PAID} AND NOT c.is_employee GROUP BY ALL"
            ),
        ),
        MetricsShopTestCase(
            description="the sales export's revenue by channel is the sales view's",
            query=(
                "--view",
                "sales",
                "--metrics",
                "orders.revenue",
                "--group-by",
                "orders__channel",
            ),
            expected_sql=(
                'SELECT "orders__channel", sum("orders.revenue") FROM bi_exports.sales GROUP BY ALL'
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_the_shop_built_when_querying_metrics_then_rows_match_plain_sql(
    test_case: MetricsShopTestCase, shop_project: Path, tmp_path: Path
) -> None:
    output: Path = tmp_path / "result.parquet"

    result: subprocess.CompletedProcess[str] = run_metrics(
        shop_project, ("query", *test_case.query, "--format", "parquet", "--output", str(output))
    )

    assert result.returncode == 0, result.stdout + result.stderr
    expected: list[tuple[object, ...]] = shop_rows(shop_project, test_case.expected_sql)
    assert expected
    assert comparable(parquet_rows(output)) == expected
