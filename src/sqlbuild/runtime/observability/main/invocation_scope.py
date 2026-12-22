"""Invocation identity scope entrypoint."""

from collections.abc import Iterator
from contextlib import contextmanager

from dagnet.runtime.observability.main.invocation_scope import invocation_scope as _invocation_scope
from dagnet.runtime.observability.models import ExecutionIdentity

from sqlbuild.runtime.observability.constants import SQLBUILD_PRODUCER


@contextmanager
def invocation_scope(invocation_id: str | None = None) -> Iterator[ExecutionIdentity]:
    """Install a new invocation identity, generating its ID when omitted."""

    with _invocation_scope(invocation_id, producer=SQLBUILD_PRODUCER) as identity:
        yield identity
