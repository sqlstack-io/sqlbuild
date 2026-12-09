"""Statement query-tag entrypoint."""

from sqlbuild.runtime.observability.query_tags._helpers.query_tags import (
    statement_tags as _statement_tags,
)


def statement_tags() -> dict[str, str | int]:
    """The invocation, run and resource the current warehouse statement belongs to."""

    return _statement_tags()
