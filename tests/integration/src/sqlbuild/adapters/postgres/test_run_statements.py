from __future__ import annotations

from typing import Any

import pytest

from sqlbuild.adapter.contract.models import RunStatementsCancellation
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from tests.integration.src.sqlbuild.adapters._test_types import RunStatementsCancelTestCase
from tests.integration.src.sqlbuild.adapters.helpers import cancel_running_run


@pytest.mark.parametrize(
    "test_case",
    [
        RunStatementsCancelTestCase(
            description="a backend sleeping for its run is cancelled from another session",
            sql="SELECT pg_sleep(120)",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_statement_running_when_another_connection_cancels_the_run_then_it_stops(
    test_case: RunStatementsCancelTestCase,
    adapter: PostgresAdapter,
    postgres_container_config: dict[str, object],
    connection: Any,
) -> None:
    result: RunStatementsCancellation
    error: BaseException | None
    seconds: float
    result, error, seconds = cancel_running_run(
        adapter=adapter,
        connect=lambda: adapter.connect(dict(postgres_container_config)),
        worker_connection=connection,
        sql=test_case.sql,
    )

    assert (result.confirmed, result.cancelled >= 1, error is not None) == (True, True, True)
    assert seconds < test_case.max_seconds
