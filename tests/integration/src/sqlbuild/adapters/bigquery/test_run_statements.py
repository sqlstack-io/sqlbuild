from __future__ import annotations

from typing import Any

import pytest

from sqlbuild.adapter.contract.models import RunStatementsCancellation
from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from tests.integration.src.sqlbuild.adapters.bigquery._test_types import RunStatementsCancelTestCase
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import (
    build_bigquery_connection_config,
)
from tests.integration.src.sqlbuild.adapters.helpers import cancel_running_run


@pytest.mark.parametrize(
    "test_case",
    [
        RunStatementsCancelTestCase(
            description="a job computing for its run is cancelled from another client",
            sql=(
                "SELECT COUNT(*) FROM UNNEST(GENERATE_ARRAY(1, 1000000)) a, "
                "UNNEST(GENERATE_ARRAY(1, 200000)) b WHERE MOD(a * b, 7) = 3"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_statement_running_when_another_connection_cancels_the_run_then_it_stops(
    test_case: RunStatementsCancelTestCase, adapter: BigQueryAdapter
) -> None:
    worker: Any = adapter.connect(build_bigquery_connection_config())
    try:
        result: RunStatementsCancellation
        error: BaseException | None
        seconds: float
        result, error, seconds = cancel_running_run(
            adapter=adapter,
            connect=lambda: adapter.connect(build_bigquery_connection_config()),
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
