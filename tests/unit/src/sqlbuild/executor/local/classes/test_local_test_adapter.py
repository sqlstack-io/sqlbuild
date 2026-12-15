"""What the local test runner's DuckDB session returns for queries DuckDB itself gets wrong."""

from typing import Any

import pytest

from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.executor.local.classes.local_test_adapter import LocalTestAdapter
from tests.unit.src.sqlbuild.executor.local.classes._test_types import SessionQueryTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        SessionQueryTestCase(
            description="duckdb 27205: a LEFT OR-join over a RIGHT hash join",
            setup=(
                "CREATE TABLE dim AS SELECT range AS d_sk, 'day_' || range AS d_name"
                " FROM range(400)",
                "CREATE TABLE inv AS SELECT range % 400 AS inv_date_sk,"
                " range % 1000 AS inv_item_sk FROM range(3000)",
                "CREATE TABLE fact AS SELECT range % 1000 AS item_sk,"
                " range % 400 AS sold_date_sk, range % 50 AS q FROM range(10000)",
                "CREATE TABLE ret AS SELECT range % 1000 AS r_item_sk,"
                " (range * 7) % 400 AS r_date_sk FROM range(1500)",
            ),
            query=(
                "SELECT d.d_name, f.q FROM inv AS i JOIN dim AS d ON i.inv_date_sk = d.d_sk"
                " LEFT JOIN fact AS f ON i.inv_item_sk = f.item_sk"
                " AND f.sold_date_sk = i.inv_date_sk"
                " LEFT JOIN ret AS r ON i.inv_item_sk = r.r_item_sk OR r.r_date_sk = i.inv_date_sk"
                " ORDER BY 1 LIMIT 2"
            ),
            expected_rows=(("day_0", 0), ("day_0", 0)),
        ),
        SessionQueryTestCase(
            description="duckdb 2.0.0: a CASE passing a hash join's dictionary through for some chunks only",
            setup=(
                "CREATE TABLE positions AS SELECT range AS k, range % 10 AS day,"
                " CASE (range // 2048) % 3 WHEN 0 THEN 'EUR' WHEN 1 THEN 'USD'"
                " ELSE ['USD', 'EUR'][1 + range % 2] END AS currency FROM range(500000)",
                "CREATE TABLE rates AS SELECT range AS day, 1.0 + range / 100 AS fx_rate,"
                " 'rate_' || range AS rate_name FROM range(10)",
            ),
            query=(
                "SELECT count(*), round(sum(rate), 2), round(sum(fx_rate), 2),"
                " count(*) FILTER (WHERE rate <> fx_rate), count(DISTINCT rate_name)"
                " FROM (SELECT k, fx_rate, rate_name,"
                " CASE WHEN currency = 'USD' THEN 1.0::DOUBLE ELSE fx_rate END AS rate"
                " FROM positions JOIN rates USING (day)) WHERE (k * rate) % 997 < 20"
            ),
            expected_rows=((10034, 10268.95, 10485.31, 4325, 10),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_query_duckdb_mis_executes_when_a_local_test_runs_it_then_its_session_returns_the_rows(
    test_case: SessionQueryTestCase,
) -> None:
    adapter: LocalTestAdapter = LocalTestAdapter(
        project_adapter=DuckDbAdapter(), schema=None, time_zone=None, function_sources={}
    )
    connection: Any = adapter.connect({"database": ":memory:"})
    for sql in test_case.setup:
        _ = adapter.execute(connection=connection, sql=sql)
    assert adapter.query(connection=connection, sql=test_case.query, limit=None).rows == (
        test_case.expected_rows
    )
