"""Invocation query-tag scope entrypoint."""

from collections.abc import Iterator, Mapping
from contextlib import contextmanager

from sqlbuild.runtime.observability._helpers.query_tags import (
    invocation_tags_scope as _invocation_tags_scope,
)


@contextmanager
def invocation_tags_scope(*, command: str, target: str | None) -> Iterator[Mapping[str, str]]:
    """Name the command, target and orchestrated job on every warehouse statement it runs."""

    with _invocation_tags_scope(command=command, target=target) as installed:
        yield installed
