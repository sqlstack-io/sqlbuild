"""Hold a running Python step's cancel scope where a termination reaches it."""

from __future__ import annotations

from collections.abc import Generator
from contextlib import contextmanager

from sqlbuild.runtime.execution_limits._helpers.running import running_steps
from sqlbuild.runtime.execution_limits.classes.cancel_scope import CancelScope


@contextmanager
def running_step_scope(*, scope: CancelScope) -> Generator[None]:
    """Let a cancel of the running steps reach `scope` while the block runs."""

    running_steps.enter(scope)
    try:
        yield
    finally:
        running_steps.leave(scope)
