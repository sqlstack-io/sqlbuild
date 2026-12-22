"""SQLBuild run identity for both standalone and nested runs."""

from collections.abc import Iterator
from contextlib import contextmanager

from dagnet.runtime.observability.main.run_scope import run_scope as _run_scope
from dagnet.runtime.observability.models import ExecutionIdentity

from sqlbuild.runtime.observability.main.identity_scope import identity_scope


@contextmanager
def run_scope(run_id: str) -> Iterator[ExecutionIdentity]:
    """Preserve the parent invocation or start a standalone SQLBuild run."""
    with _run_scope(run_id) as identity, identity_scope(identity) as installed:
        yield installed
