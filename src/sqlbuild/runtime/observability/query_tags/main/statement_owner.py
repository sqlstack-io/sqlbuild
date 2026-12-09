"""Statement owner entrypoint."""

from sqlbuild.runtime.observability.query_tags._helpers.query_tags import (
    statement_owner as _statement_owner,
)


def statement_owner() -> str | None:
    """The run the current statement belongs to, or its invocation outside a run."""

    return _statement_owner()
