"""Invocation query-tag scope entrypoint."""

from collections.abc import Iterator, Mapping
from contextlib import contextmanager

from sqlbuild.runtime.observability.query_tags._helpers.query_tags import (
    invocation_tags_scope as _invocation_tags_scope,
)


@contextmanager
def invocation_tags_scope(
    *,
    command: str | None = None,
    target: str | None = None,
    args: object = None,
    external_context: Mapping[str, object] | None = None,
) -> Iterator[Mapping[str, str]]:
    """Name the command, target and orchestrated job on every warehouse statement it runs."""

    with _invocation_tags_scope(
        command=command, target=target, args=args, external_context=external_context
    ) as installed:
        yield installed
