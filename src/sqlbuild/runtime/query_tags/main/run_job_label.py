"""BigQuery run-label entrypoint."""

from sqlbuild.runtime.query_tags._helpers.job_labels import run_job_label as _run_job_label


def run_job_label(run_id: str) -> tuple[str, str]:
    """The `sqlbuild_run` label name and value every job of run `run_id` carries."""

    return _run_job_label(run_id)
