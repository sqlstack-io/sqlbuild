"""Invocation query-tag scope entrypoint."""

from collections.abc import Iterator, Mapping
from contextlib import contextmanager

from sqlbuild.runtime.query_tags._helpers.query_tags import (
    invocation_tags_scope as _invocation_tags_scope,
)


@contextmanager
def invocation_tags_scope(
    *, args: object, target: str | None, external_context: Mapping[str, object]
) -> Iterator[Mapping[str, str]]:
    """Name the command, target and orchestrated job on every warehouse statement it runs."""

    with _invocation_tags_scope(
        args=args, target=target, external_context=external_context
    ) as installed:
        yield installed
