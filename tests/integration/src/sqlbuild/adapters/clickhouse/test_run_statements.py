from __future__ import annotations

from typing import Any

import pytest

from sqlbuild.adapter.contract.models import RunStatementsCancellation
from sqlbuild.adapters.clickhouse.classes.clickhouse_adapter import ClickHouseAdapter
from tests.integration.src.sqlbuild.adapters.clickhouse._test_types import (
    RunStatementsCancelTestCase,
)
from tests.integration.src.sqlbuild.adapters.helpers import cancel_running_run


@pytest.mark.parametrize(
    "test_case",
    [
        RunStatementsCancelTestCase(
            description="a query scanning for its run is killed from another client",
            sql="SELECT sum(sipHash64(number)) FROM numbers(1000000000000)",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_statement_running_when_another_connection_cancels_the_run_then_it_stops(
    test_case: RunStatementsCancelTestCase,
    adapter: ClickHouseAdapter,
    clickhouse_config: dict[str, object],
    connection: Any,
) -> None:
    result: RunStatementsCancellation
    error: BaseException | None
    seconds: float
    result, error, seconds = cancel_running_run(
        adapter=adapter,
        connect=lambda: adapter.connect(dict(clickhouse_config)),
        worker_connection=connection,
        sql=test_case.sql,
    )

    assert (result.confirmed, result.cancelled > 0, error is not None) == (
        test_case.expected_confirmed,
        test_case.expected_cancelled_any,
        test_case.expected_statement_failed,
    )
    assert seconds < test_case.expected_within_seconds
