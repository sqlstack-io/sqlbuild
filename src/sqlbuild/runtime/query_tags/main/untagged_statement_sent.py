"""Untagged statement report entrypoint."""

from sqlbuild.runtime.query_tags._helpers.query_tags import (
    untagged_statement_sent as _untagged_statement_sent,
)


def untagged_statement_sent() -> None:
    """Report a warehouse statement going without its tag after the warehouse rejected it."""

    return _untagged_statement_sent()
