"""A dataset create refused on the metadata rate limit after another build made it goes on."""

from __future__ import annotations

from contextlib import nullcontext

import pytest

from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from sqlbuild.adapters.bigquery.classes.bigquery_connection import _BigQueryConnection
from tests.unit.src.sqlbuild.adapters.bigquery._test_types import DatasetCreateRaceTestCase
from tests.unit.src.sqlbuild.adapters.bigquery.helpers import (
    FakeBigQueryFailingClient,
    build_failing_create_client,
)

_RATE_LIMITED: str = (
    "403 Exceeded rate limits: too many dataset metadata update operations for this dataset. "
    "For more information, see https://cloud.google.com/bigquery/docs/troubleshoot-quotas"
)


@pytest.mark.parametrize(
    "test_case",
    [
        DatasetCreateRaceTestCase(
            description="a create refused while another build made the dataset goes on",
            create_error=_RATE_LIMITED,
            dataset_exists=True,
            expected_outcome=nullcontext(),
        ),
        DatasetCreateRaceTestCase(
            description="a rate-limited create of a dataset that still doesn't exist fails",
            create_error=_RATE_LIMITED,
            dataset_exists=False,
            expected_outcome=pytest.raises(AdapterUserError, match="rate limits"),
        ),
        DatasetCreateRaceTestCase(
            description="a create refused for another reason fails although the dataset exists",
            create_error="403 Access Denied: Project orders: User does not have permission",
            dataset_exists=True,
            expected_outcome=pytest.raises(AdapterUserError, match="Access Denied"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_dataset_create_refused_when_ensuring_the_schema_then_only_a_lost_race_is_accepted(
    test_case: DatasetCreateRaceTestCase,
) -> None:
    client: FakeBigQueryFailingClient = build_failing_create_client(
        query_error=RuntimeError(test_case.create_error),
        dataset_exists=test_case.dataset_exists,
    )
    connection: _BigQueryConnection = _BigQueryConnection(client=client, location=None)

    with test_case.expected_outcome:
        BigQueryAdapter().ensure_schema(
            connection=connection,
            database="orders-project",
            schema="orders_state",
            statement_recorder=StatementRecorder(),
        )

    assert [sql for sql, _location in client.queries] == [
        "CREATE SCHEMA IF NOT EXISTS `orders-project.orders_state`"
    ]
