from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from tests.unit.src.sqlbuild.executor.load_sessions.classes.helpers import (
    FakeBigQueryClient,
    FakeDoneJob,
)


@dataclass(frozen=True)
class BigQueryJobTestCase:
    description: str
    # The `jobs.insert` body SQLLoad sends.
    job: dict[str, Any]
    # The job's final status, as BigQuery reports it; an `errorResult` fails `result()`.
    final_status: dict[str, Any]
    # The fake job class: one that finishes, or one whose `result()` raises.
    job_type: type[FakeDoneJob]
    expected_result_waited: bool
    client_type: type[FakeBigQueryClient] = FakeBigQueryClient
