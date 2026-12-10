"""BigQuery job labels carrying the current statement's SQLBuild attribution."""

from __future__ import annotations

import re

from sqlbuild.runtime.query_tags.main.statement_tags import statement_tags

_LABEL_PREFIX: str = "sqlbuild_"
_LABEL_VALUE_LIMIT: int = 63
_LABEL_DISALLOWED: re.Pattern[str] = re.compile(r"[^a-z0-9_-]")
_RENAMED_KEYS: dict[str, str] = {
    "invocation_id": "invocation",
    "run_id": "run",
    "resource_name": "resource",
}
_SKIPPED_KEYS: frozenset[str] = frozenset({"app"})
_UNPREFIXED_KEYS: frozenset[str] = frozenset({"user"})


def run_job_label(run_id: str) -> tuple[str, str]:
    """The label name and value every job of run `run_id` carries."""

    return _LABEL_PREFIX + _RENAMED_KEYS["run_id"], _label_value(run_id)


def job_labels() -> dict[str, str]:
    """`sqlbuild_*` and `user` job labels, values cut to BigQuery's characters and 63 long."""

    labels: dict[str, str] = {}
    for key, value in statement_tags().items():
        if key in _SKIPPED_KEYS:
            continue
        name: str = key if key in _UNPREFIXED_KEYS else _LABEL_PREFIX + _RENAMED_KEYS.get(key, key)
        labels[name] = _label_value(str(value))
    return labels


def _label_value(value: str) -> str:
    return _LABEL_DISALLOWED.sub("_", value.lower())[:_LABEL_VALUE_LIMIT]
