from __future__ import annotations

from typing import Any

import pytest

from sqlbuild.adapter.contract.models import RunStatementsCancellation
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from tests.integration.src.sqlbuild.adapters.helpers import cancel_running_run
from tests.integration.src.sqlbuild.adapters.snowflake._test_types import (
    RunStatementsCancelTestCase,
)
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import (
    build_snowflake_connection_config,
)


@pytest.mark.parametrize(
    "test_case",
    [
        RunStatementsCancelTestCase(
            description="a statement generating rows for its run is cancelled from another session",
            sql="SELECT COUNT(*) FROM TABLE(GENERATOR(TIMELIMIT => 120))",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_statement_running_when_another_connection_cancels_the_run_then_it_stops(
    test_case: RunStatementsCancelTestCase, adapter: SnowflakeAdapter
) -> None:
    worker: Any = adapter.connect(build_snowflake_connection_config())
    try:
        result: RunStatementsCancellation
        error: BaseException | None
        seconds: float
        result, error, seconds = cancel_running_run(
            adapter=adapter,
            connect=lambda: adapter.connect(build_snowflake_connection_config()),
            worker_connection=worker,
            sql=test_case.sql,
        )
    finally:
        adapter.close(worker)

    assert (result.confirmed, result.cancelled > 0, error is not None) == (
        test_case.expected_confirmed,
        test_case.expected_cancelled_any,
        test_case.expected_statement_failed,
    )
    assert seconds < test_case.expected_within_seconds
