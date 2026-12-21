"""Let the build's cancel or termination reach a SQLLoad run while it loads."""

from __future__ import annotations

from collections.abc import Iterator
from contextlib import contextmanager

from dagnet.runtime.execution_limits.classes.cancel_scope import CancelScope
from dagnet.runtime.execution_limits.main.running_step_scope import running_step_scope

from sqlbuild._native import SqlloadCancel


@contextmanager
def cancellable_load(*, node: str) -> Iterator[SqlloadCancel]:
    """A handle for node `node`'s SQLLoad run that the build's cancel cancels during the block."""
    cancel: SqlloadCancel = SqlloadCancel()
    scope: CancelScope = CancelScope(node=node, grace_seconds=0.0)
    with running_step_scope(scope=scope), scope.on_cancel(cancel.cancel):
        yield cancel
