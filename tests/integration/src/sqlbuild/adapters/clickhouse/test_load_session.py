from __future__ import annotations

from typing import Any

import pytest

from sqlbuild.adapter.contract.models import QueryResult
from sqlbuild.adapters.clickhouse.classes.clickhouse_adapter import ClickHouseAdapter
from sqlbuild.executor.load_sessions.classes.load_session import LoadSession
from tests.integration.src.sqlbuild.adapters.clickhouse._test_types import (
    ClickHouseWrittenRowsTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseWrittenRowsTestCase(
            description="a secret with each character SQLLoad escapes, and a quote",
            sent="a\\\\b\\tc\\nd'e",
            expected_stored="a\\b\tc\nd'e",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_escaped_parameters_when_writing_rows_then_each_value_arrives_unchanged(
    test_case: ClickHouseWrittenRowsTestCase,
    adapter: ClickHouseAdapter,
    connection: Any,
    clickhouse_schema: str,
) -> None:
    table: str = f"{clickhouse_schema}.landed"
    adapter.execute(
        connection=connection,
        sql=f"CREATE TABLE {table} (n UInt8, secret String) ENGINE = MergeTree ORDER BY n",
    )
    session: LoadSession = LoadSession(adapter=adapter, connection=connection)

    written: int = session.write_rows(
        statement=f"INSERT INTO {table} SELECT number, {{secret:String}} FROM numbers(3)",
        parameters=[("param_secret", test_case.sent)],
    )

    result: QueryResult = adapter.query(
        connection=connection, sql=f"SELECT DISTINCT secret FROM {table}", limit=None
    )
    assert written == 3
    assert [tuple(row) for row in result.rows] == [(test_case.expected_stored,)]
