"""Keyed cursor delete_insert on Snowflake keeps its deletes and insert in one transaction."""

from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import ReplacementKey
from tests.unit.src.sqlbuild.adapters.snowflake._test_types import (
    SnowflakeKeyedCursorDeleteInsertTestCase,
    SnowflakeKeyedDeleteInsertFailureTestCase,
)
from tests.unit.src.sqlbuild.adapters.snowflake.helpers import (
    RecordingSnowflakeAdapter,
    fail_statement,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeKeyedCursorDeleteInsertTestCase(
            description="DDL that commits stays outside the transaction around the deletes",
            unique_key=("order_id",),
            expected_prefixes=(
                "CREATE",
                "BEGIN",
                "DELETE FROM ANALYTICS.MARTS.ORDERS WHERE",
                "DELETE FROM ANALYTICS.MARTS.ORDERS USING",
                "DELETE FROM ANALYTICS.MARTS.ORDERS WHERE (",
                "INSERT",
                "COMMIT",
                "DROP",
            ),
            expected_inserted=3,
        ),
        SnowflakeKeyedCursorDeleteInsertTestCase(
            description="an unkeyed window keeps its delete and insert in one transaction",
            unique_key=(),
            expected_prefixes=(
                "BEGIN",
                "DELETE FROM ANALYTICS.MARTS.ORDERS WHERE",
                "INSERT",
                "COMMIT",
            ),
            expected_inserted=3,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_cursor_window_when_replacing_then_snowflake_commits_deletes_with_insert(
    test_case: SnowflakeKeyedCursorDeleteInsertTestCase,
) -> None:
    adapter: RecordingSnowflakeAdapter = RecordingSnowflakeAdapter()

    inserted: int | None = adapter.delete_insert_cursor(
        connection=object(),
        destination="ANALYTICS.MARTS.ORDERS",
        sql="SELECT * FROM ANALYTICS.MARTS.ORDERS__DELTA",
        cursor_column="updated_at",
        cursor_start="2026-01-02",
        cursor_end="2026-01-03",
        statement_recorder=StatementRecorder(),
        key=ReplacementKey(columns=test_case.unique_key),
    )

    assert len(adapter.executed) == len(test_case.expected_prefixes)
    assert all(
        statement.startswith(prefix)
        for statement, prefix in zip(adapter.executed, test_case.expected_prefixes, strict=True)
    )
    assert inserted == test_case.expected_inserted


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeKeyedDeleteInsertFailureTestCase(
            description="a failing insert rolls the key delete back",
            failing_keyword="INSERT",
            expected_prefixes=(
                "CREATE",
                "BEGIN",
                "DELETE FROM ANALYTICS.MARTS.ORDERS USING",
                "DELETE FROM ANALYTICS.MARTS.ORDERS WHERE (",
                "INSERT",
                "ROLLBACK",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_failure_after_delete_when_keyed_delete_insert_then_snowflake_rolls_back(
    test_case: SnowflakeKeyedDeleteInsertFailureTestCase,
) -> None:
    adapter: RecordingSnowflakeAdapter = RecordingSnowflakeAdapter(
        failures={test_case.failing_keyword: fail_statement}
    )

    with pytest.raises(RuntimeError, match="statement failed"):
        adapter.delete_insert(
            connection=object(),
            destination="ANALYTICS.MARTS.ORDERS",
            sql="SELECT * FROM ANALYTICS.MARTS.ORDERS__DELTA",
            statement_recorder=StatementRecorder(),
            key=ReplacementKey(columns=("order_id",)),
        )

    assert len(adapter.executed) == len(test_case.expected_prefixes)
    assert all(
        statement.startswith(prefix)
        for statement, prefix in zip(adapter.executed, test_case.expected_prefixes, strict=True)
    )
