"""Untagged statement listener scope entrypoint."""

from collections.abc import Callable, Iterator
from contextlib import contextmanager

from sqlbuild.runtime.query_tags._helpers.query_tags import (
    untagged_statements_reported as _untagged_statements_reported,
)


@contextmanager
def untagged_statements_reported(listener: Callable[[], None]) -> Iterator[None]:
    """Call `listener` for each warehouse statement sent without its tag inside this scope."""

    with _untagged_statements_reported(listener):
        yield
