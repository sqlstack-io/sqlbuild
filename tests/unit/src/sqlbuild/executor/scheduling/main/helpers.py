"""Shared helpers for the failed-result tests."""

from __future__ import annotations


def raised(error: BaseException) -> BaseException:
    """`error` after it is raised and caught, so it carries a traceback."""

    try:
        raise error
    except BaseException as caught:
        return caught


class MessageNoneError(Exception):
    """An exception whose `message` attribute is set but empty, as some client libraries do."""

    message: str | None = None
