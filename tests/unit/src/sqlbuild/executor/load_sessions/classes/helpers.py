from __future__ import annotations

from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pyarrow
import pyarrow.ipc
from google.api_core.exceptions import BadRequest, Conflict


def arrow_batch(*, ids: list[int], schema: Any) -> Any:
    """A record batch of `schema` holding rows `ids`, each labelled `row-<id>`."""
    return pyarrow.record_batch([ids, [f"row-{i}" for i in ids]], schema=schema)


def written_arrow(folder: Path) -> tuple[list[str], Any]:
    """The names of the files in `folder`, and the Arrow IPC file the first one holds."""
    names: list[str] = sorted(path.name for path in folder.iterdir())
    return names, pyarrow.ipc.open_file(str(folder / names[0])).read_all()


class FakeDoneJob:
    """A query job that finishes; `result()` returns."""

    def __init__(self, *, properties: dict[str, Any]) -> None:
        self._properties: dict[str, Any] = properties
        self.waited: bool = False

    def result(self) -> None:
        self.waited = True


class FakeFailedJob(FakeDoneJob):
    """A query job whose status holds an error; `result()` raises, as the client's does."""

    def result(self) -> None:
        self.waited = True
        raise BadRequest(self._properties["status"]["errorResult"]["message"])


class FakeBigQueryClient:
    """Records each query the session starts and answers it with a job in `final_status`."""

    def __init__(self, *, final_status: dict[str, Any], job_type: type[FakeDoneJob]) -> None:
        self.final_status: dict[str, Any] = final_status
        self.job_type: type[FakeDoneJob] = job_type
        self.calls: list[dict[str, Any]] = []
        self.jobs: list[FakeDoneJob] = []

    def query(
        self, query: str, *, job_config: Any, job_id: str | None, location: str | None
    ) -> FakeDoneJob:
        self.calls.append(
            {"query": query, "job_config": job_config, "job_id": job_id, "location": location}
        )
        job: FakeDoneJob = self.job_type(
            properties={"jobReference": {"jobId": job_id}, "status": self.final_status}
        )
        self.jobs.append(job)
        return job


class FakeRetriedInsertClient(FakeBigQueryClient):
    """An insert BigQuery ran whose response was lost: the retry finds the job already exists."""

    def query(
        self, query: str, *, job_config: Any, job_id: str | None, location: str | None
    ) -> FakeDoneJob:
        super().query(query, job_config=job_config, job_id=job_id, location=location)
        raise Conflict(f"Already Exists: Job {job_id}")

    def get_job(self, job_id: str | None, *, location: str | None) -> FakeDoneJob:
        return self.jobs[-1]


class FakeBigQueryConnection:
    def __init__(self, *, client: FakeBigQueryClient | FakeArrowBigQueryClient) -> None:
        self.client: FakeBigQueryClient | FakeArrowBigQueryClient = client
        self.location: str = "EU"

    @staticmethod
    def bounded_by_build_deadline(job_config: Any) -> Any:
        return job_config

    @staticmethod
    def job_outcome(job: Any) -> Any:
        return job.result()


class FakeArrowCursor:
    """A Databricks cursor whose `fetchmany_arrow` hands out `tables` in turn, then empty ones."""

    def __init__(self, *, tables: list[Any], schema: Any) -> None:
        self._tables: Iterator[Any] = iter(tables)
        self._schema: Any = schema
        self.fetch_sizes: list[int] = []
        self.closed: bool = False

    def close(self) -> None:
        self.closed = True

    def fetchmany_arrow(self, size: int) -> Any:
        self.fetch_sizes.append(size)
        return next(self._tables, self._schema.empty_table())


class FakeDatabricksConnection:
    """Runs each statement on a `FakeArrowCursor` and records it."""

    def __init__(self, *, cursor: FakeArrowCursor) -> None:
        self._cursor: FakeArrowCursor = cursor
        self.executed: list[str] = []

    def execute(self, sql: str) -> FakeArrowCursor:
        self.executed.append(sql)
        return self._cursor


class FakeArrowRows:
    """A query result of `total_rows` whose `to_arrow_iterable` yields `batches`."""

    def __init__(self, *, batches: list[Any], total_rows: int) -> None:
        self._batches: list[Any] = batches
        self.total_rows: int = total_rows
        self.storage_clients: list[Any] = []

    def result(self) -> FakeArrowRows:
        return self

    def to_arrow_iterable(self, *, bqstorage_client: Any) -> Any:
        self.storage_clients.append(bqstorage_client)
        return iter(self._batches)


class FakeArrowBigQueryClient:
    """Answers every query with `rows` and records it."""

    def __init__(self, *, rows: FakeArrowRows) -> None:
        self.rows: FakeArrowRows = rows
        self.queries: list[str] = []
        self._credentials: object = object()

    def query(self, query: str, *, job_config: Any, location: str | None) -> FakeArrowRows:
        self.queries.append(query)
        return self.rows


class FakeStorageClient:
    """A BigQuery Storage Read client that records whether it was closed."""

    def __init__(self, *, credentials: object) -> None:
        self.credentials: object = credentials
        self.closed: bool = False

    def __enter__(self) -> FakeStorageClient:
        return self

    def __exit__(self, *_: object) -> None:
        self.closed = True
