"""Invocation query-tag scope entrypoint."""

from collections.abc import Callable, Iterator, Mapping
from contextlib import contextmanager

from sqlbuild.runtime.query_tags._helpers.query_tags import (
    invocation_tags_scope as _invocation_tags_scope,
)


@contextmanager
def invocation_tags_scope(
    *,
    command: str | None = None,
    target: str | None = None,
    args: object = None,
    external_context: Mapping[str, object] | None = None,
    untagged_listener: Callable[[], None] | None = None,
) -> Iterator[Mapping[str, str]]:
    """Name the command, target and orchestrated job on every warehouse statement it runs, and
    call `untagged_listener` before one goes without them."""

    with _invocation_tags_scope(
        command=command,
        target=target,
        args=args,
        external_context=external_context,
        untagged_listener=untagged_listener,
    ) as installed:
        yield installed
