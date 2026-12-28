"""What the local test runner's DuckDB session returns for queries DuckDB itself gets wrong."""

from typing import Any

import pytest

from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.local.classes import local_test_adapter
from sqlbuild.executor.local.classes.local_test_adapter import LocalTestAdapter
from sqlbuild.executor.local.constants import CONVERTED_DIALECT, SQLBABEL_PANIC_CATEGORY
from sqlbuild.executor.local.models import ConvertedSql
from tests.unit.src.sqlbuild.executor.local.classes._test_types import (
    RefusedExecutionTestCase,
    SessionQueryTestCase,
)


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
        project_adapter=DuckDbAdapter(),
        schema=None,
        time_zone=None,
        function_sources={},
        sql_function_keys={},
    )
    connection: Any = adapter.connect({"database": ":memory:"})
    for sql in test_case.setup:
        _ = adapter.execute(connection=connection, sql=sql)
    assert adapter.query(connection=connection, sql=test_case.query, limit=None).rows == (
        test_case.expected_rows
    )


class _ConvertingAdapter(DuckDbAdapter):
    """A project adapter whose SQL the local runner converts before DuckDB runs it."""

    def sql_analysis_dialect(self) -> str | None:
        return CONVERTED_DIALECT


@pytest.mark.parametrize(
    "test_case",
    [
        RefusedExecutionTestCase(
            description="a refusal names its code and label",
            refusal={"code": "SB201", "label": "lazy quantifier", "construct": "*?"},
            expected_text="SB201: lazy quantifier",
        ),
        RefusedExecutionTestCase(
            description="a panic names its category and message",
            refusal={
                "category": SQLBABEL_PANIC_CATEGORY,
                "construct": "byte index 13 is not a char boundary",
                "reason": "report it",
            },
            expected_text=f"{SQLBABEL_PANIC_CATEGORY}: byte index 13 is not a char boundary",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sqlbabel_refuses_sql_a_local_test_runs_when_executed_then_the_error_names_why(
    test_case: RefusedExecutionTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    refused: ConvertedSql = ConvertedSql(
        converted=False, sql="", macros=(), refusals=(test_case.refusal,), rendered="SELECT 1"
    )
    monkeypatch.setattr(local_test_adapter, "converted", lambda **_: refused)
    adapter: LocalTestAdapter = LocalTestAdapter(
        project_adapter=_ConvertingAdapter(),
        schema=None,
        time_zone=None,
        function_sources={},
        sql_function_keys={},
    )
    connection: Any = adapter.connect({"database": ":memory:"})

    with pytest.raises(ExecutorInputError) as raised:
        _ = adapter.execute(connection=connection, sql="SELECT 1")

    assert test_case.expected_text in str(raised.value)
