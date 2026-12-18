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
