"""BigQuery job labels carrying the current statement's SQLBuild attribution."""

from __future__ import annotations

import re

from sqlbuild.runtime.observability.main.statement_tags import statement_tags

_LABEL_PREFIX: str = "sqlbuild_"
_LABEL_VALUE_LIMIT: int = 63
_LABEL_DISALLOWED: re.Pattern[str] = re.compile(r"[^a-z0-9_-]")
_RENAMED_KEYS: dict[str, str] = {"run_id": "run", "resource_name": "resource"}
_SKIPPED_KEYS: frozenset[str] = frozenset({"app"})


def job_labels() -> dict[str, str]:
    """Labels a job carries, such as `sqlbuild_run` and `sqlbuild_resource`, in BigQuery's form.

    Values keep only lowercase letters, digits, `_` and `-`, at most 63 characters.
    """

    labels: dict[str, str] = {}
    for key, value in statement_tags().items():
        if key in _SKIPPED_KEYS:
            continue
        name: str = _LABEL_PREFIX + _RENAMED_KEYS.get(key, key)
        labels[name] = _LABEL_DISALLOWED.sub("_", str(value).lower())[:_LABEL_VALUE_LIMIT]
    return labels
