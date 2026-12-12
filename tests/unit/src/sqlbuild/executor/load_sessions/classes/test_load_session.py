from __future__ import annotations

import json
from typing import Any

import pytest

from sqlbuild.adapters.bigquery.classes.bigquery_adapter import BigQueryAdapter
from sqlbuild.executor.load_sessions.classes.load_session import LoadSession
from tests.unit.src.sqlbuild.executor.load_sessions.classes._test_types import (
    BigQueryJobTestCase,
)
from tests.unit.src.sqlbuild.executor.load_sessions.classes.helpers import (
    FakeBigQueryClient,
    FakeBigQueryConnection,
    FakeDoneJob,
    FakeFailedJob,
    FakeRetriedInsertClient,
)

_QUERY: str = "INSERT INTO `p.raw.orders` SELECT * FROM `p.raw.orders_staged`"
_FAILED: dict[str, Any] = {
    "state": "DONE",
    "errorResult": {"reason": "invalidQuery", "message": "Syntax error"},
}


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryJobTestCase(
            description="a write runs as a query job and waits for it",
            job={
                "jobReference": {"jobId": "sqlload_1"},
                "configuration": {"query": {"query": _QUERY, "useLegacySql": False}},
            },
            final_status={"state": "DONE"},
            job_type=FakeDoneJob,
            expected_result_waited=True,
        ),
        BigQueryJobTestCase(
            description="a failed job returns its error result instead of raising",
            job={
                "jobReference": {"jobId": "sqlload_2"},
                "configuration": {"query": {"query": _QUERY, "useLegacySql": False}},
            },
            final_status=_FAILED,
            job_type=FakeFailedJob,
            expected_result_waited=True,
        ),
        BigQueryJobTestCase(
            description="a retried insert BigQuery already ran returns that job, not a failure",
            job={
                "jobReference": {"jobId": "sqlload_3"},
                "configuration": {"query": {"query": _QUERY, "useLegacySql": False}},
            },
            final_status={"state": "DONE"},
            job_type=FakeDoneJob,
            expected_result_waited=True,
            client_type=FakeRetriedInsertClient,
        ),
        BigQueryJobTestCase(
            description="a dry run returns at once",
            job={
                "configuration": {
                    "dryRun": True,
                    "query": {"query": _QUERY, "useLegacySql": False},
                }
            },
            final_status={"state": "DONE"},
            job_type=FakeDoneJob,
            expected_result_waited=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_bigquery_job_when_the_session_runs_it_then_its_final_resource_returns(
    test_case: BigQueryJobTestCase,
) -> None:
    client: FakeBigQueryClient = test_case.client_type(
        final_status=test_case.final_status, job_type=test_case.job_type
    )
    session: LoadSession = LoadSession(
        adapter=BigQueryAdapter(), connection=FakeBigQueryConnection(client=client)
    )

    resource: dict[str, Any] = json.loads(session.bigquery_job(job=json.dumps(test_case.job)))

    (call,) = client.calls
    assert call["query"] == _QUERY
    assert call["job_id"] == test_case.job.get("jobReference", {}).get("jobId")
    assert call["location"] == "EU"
    assert bool(call["job_config"].dry_run) is bool(test_case.job["configuration"].get("dryRun"))
    assert call["job_config"].use_legacy_sql is False
    assert client.jobs[0].waited is test_case.expected_result_waited
    assert resource["status"] == test_case.final_status
