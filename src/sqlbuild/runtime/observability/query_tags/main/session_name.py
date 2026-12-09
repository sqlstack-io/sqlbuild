"""Connection session-name entrypoint."""

from sqlbuild.runtime.observability.query_tags._helpers.query_tags import (
    session_name as _session_name,
)


def session_name(*, user_name: str | None, limit: int) -> str:
    """`sqlbuild-<run>` after the user's own session name, within `limit` bytes."""

    return _session_name(user_name=user_name, limit=limit)
