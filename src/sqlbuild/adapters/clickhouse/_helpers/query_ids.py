"""The part of a ClickHouse query_id that names the run its query belongs to."""

from __future__ import annotations

import re

_QUERY_ID_PREFIX: str = "sqlbuild"
_QUERY_ID_DISALLOWED: re.Pattern[str] = re.compile(r"[^A-Za-z0-9_]")


def query_id_owner(owner: str | None) -> str:
    """`sqlbuild-<owner>` with characters outside letters, digits and `_` made `_`."""

    if owner is None:
        return _QUERY_ID_PREFIX
    return f"{_QUERY_ID_PREFIX}-{_QUERY_ID_DISALLOWED.sub('_', owner)}"
