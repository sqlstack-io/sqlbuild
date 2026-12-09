"""BigQuery job-label entrypoint."""

from sqlbuild.runtime.observability.query_tags._helpers.job_labels import job_labels as _job_labels


def job_labels() -> dict[str, str]:
    """`sqlbuild_*` labels naming the current statement's invocation, run and resource."""

    return _job_labels()
