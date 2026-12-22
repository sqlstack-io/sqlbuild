"""Restore a SQLBuild invocation on a worker that only received its identity."""

from collections.abc import Iterator
from contextlib import contextmanager

from dagnet.runtime.observability.main.identity_scope import identity_scope as _identity_scope
from dagnet.runtime.observability.models import ExecutionIdentity

from sqlbuild.runtime.observability.main.invocation_scope import invocation_scope


@contextmanager
def identity_scope(identity: ExecutionIdentity) -> Iterator[ExecutionIdentity]:
    """Bind the host producer as well as the full execution snapshot."""
    with invocation_scope(identity.invocation_id), _identity_scope(identity) as installed:
        yield installed
