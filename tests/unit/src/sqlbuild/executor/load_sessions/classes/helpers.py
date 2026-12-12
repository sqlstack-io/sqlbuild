from __future__ import annotations

from typing import Any

from google.api_core.exceptions import BadRequest, Conflict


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
    def __init__(self, *, client: FakeBigQueryClient) -> None:
        self.client: FakeBigQueryClient = client
        self.location: str = "EU"

    @staticmethod
    def bounded_by_build_deadline(job_config: Any) -> Any:
        return job_config
