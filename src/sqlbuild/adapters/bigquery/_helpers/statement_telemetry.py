"""Safe BigQuery statement telemetry extraction."""

from typing import Any


def affected_rows(*, job: Any) -> int | None:
    """Return BigQuery's reliable nonnegative DML affected-row count."""

    value: object | None = getattr(job, "num_dml_affected_rows", None)
    if isinstance(value, bool) or not isinstance(value, int) or value < 0:
        return None
    return value


def script_affected_rows(*, client: Any, job: Any) -> int | None:
    """A multi-statement job's DML count, which BigQuery reports only on its child jobs."""

    from google.api_core.exceptions import GoogleAPIError

    try:
        counts: list[int | None] = [
            affected_rows(job=child) for child in client.list_jobs(parent_job=job)
        ]
    except GoogleAPIError:
        # Listing jobs needs bigquery.jobs.list; without it the statement still succeeded.
        return None
    known: list[int] = [count for count in counts if count is not None]
    return sum(known) if known else None
