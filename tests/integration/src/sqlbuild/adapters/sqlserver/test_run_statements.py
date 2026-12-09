from __future__ import annotations

from typing import Any

import pytest

from sqlbuild.adapter.contract.models import RunStatementsCancellation
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from tests.integration.src.sqlbuild.adapters.helpers import cancel_running_run
from tests.integration.src.sqlbuild.adapters.sqlserver._test_types import (
    RunStatementsCancelTestCase,
)


@pytest.mark.parametrize(
    "test_case",
    [
        RunStatementsCancelTestCase(
            description="a session waiting for its run is ended from another session",
            sql="WAITFOR DELAY '00:02:00'",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_statement_running_when_another_connection_cancels_the_run_then_it_stops(
    test_case: RunStatementsCancelTestCase,
    adapter: SqlServerAdapter,
    sqlserver_container_config: dict[str, object],
    connection: Any,
) -> None:
    result: RunStatementsCancellation
    error: BaseException | None
    seconds: float
    result, error, seconds = cancel_running_run(
        adapter=adapter,
        connect=lambda: adapter.connect(dict(sqlserver_container_config)),
        worker_connection=connection,
        sql=test_case.sql,
    )

    assert (result.confirmed, result.cancelled > 0, error is not None) == (
        test_case.expected_confirmed,
        test_case.expected_cancelled_any,
        test_case.expected_statement_failed,
    )
    assert seconds < test_case.expected_within_seconds
