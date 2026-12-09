from __future__ import annotations

from typing import Any

import pytest

from sqlbuild.adapter.contract.models import RunStatementsCancellation
from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from tests.integration.src.sqlbuild.adapters.databricks._test_types import (
    RunStatementsCancelTestCase,
)
from tests.integration.src.sqlbuild.adapters.databricks.helpers import (
    build_databricks_connection_config,
)
from tests.integration.src.sqlbuild.adapters.helpers import cancel_running_run


@pytest.mark.parametrize(
    "test_case",
    [
        RunStatementsCancelTestCase(
            description="a statement computing for its run is cancelled from another session",
            sql="SELECT count(*) FROM range(0, 200000000000) WHERE (id * 7) % 13 = 3",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_statement_running_when_another_connection_cancels_the_run_then_it_stops(
    test_case: RunStatementsCancelTestCase, adapter: DatabricksAdapter
) -> None:
    worker: Any = adapter.connect(build_databricks_connection_config())
    try:
        result: RunStatementsCancellation
        error: BaseException | None
        seconds: float
        result, error, seconds = cancel_running_run(
            adapter=adapter,
            connect=lambda: adapter.connect(build_databricks_connection_config()),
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
