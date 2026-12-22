"""Let the build's cancel or termination reach a SQLLoad run while it loads."""

from __future__ import annotations

from collections.abc import Iterator
from contextlib import contextmanager

from dagnet.runtime.execution_limits.classes.cancel_scope import CancelScope
from dagnet.runtime.execution_limits.main.running_step_scope import running_step_scope

from sqlbuild._native import SqlloadCancel
from sqlbuild.runtime.execution_limits.main.running_load_scope import running_load_scope


@contextmanager
def cancellable_load(*, node: str) -> Iterator[SqlloadCancel]:
    """A handle for node `node`'s SQLLoad run that the build's cancel or a Ctrl+C cancels."""
    cancel: SqlloadCancel = SqlloadCancel()
    scope: CancelScope = CancelScope(node=node, grace_seconds=0.0)
    with running_step_scope(scope=scope), scope.on_cancel(cancel.cancel), running_load_scope():
        yield cancel
