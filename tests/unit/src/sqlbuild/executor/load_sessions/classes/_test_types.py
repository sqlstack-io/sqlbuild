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


@dataclass(frozen=True)
class DatabricksArrowTestCase:
    description: str
    # The ids of each table the cursor's `fetchmany_arrow` hands out before an empty one.
    tables: list[list[int]]
    expected_ids: list[int]
    expected_fetch_count: int


@dataclass(frozen=True)
class BigQueryArrowTestCase:
    description: str
    # The ids of each record batch the query's `to_arrow_iterable` yields.
    batches: list[list[int]]
    # The rows the query job's result says it holds.
    total_rows: int
    expected_schema: Any
    expected_rows: list[dict[str, Any]]
    expected_count: int


@dataclass(frozen=True)
class SnowflakeStageTestCase:
    description: str
    folder_name: str
    # The folder's name as the GET statement quotes it.
    expected_location: str


@dataclass(frozen=True)
class RefusedCallTestCase:
    description: str
    call: str
    # The call's arguments other than `folder`.
    arguments: dict[str, str]
    expected_message: str
