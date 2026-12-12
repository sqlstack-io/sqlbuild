"""Find a running Python step's cancel scope."""

from __future__ import annotations

from sqlbuild.runtime.execution_limits._helpers.running import running_steps
from sqlbuild.runtime.execution_limits.classes.cancel_scope import CancelScope


def running_step(*, node: str) -> CancelScope | None:
    """The cancel scope of the running step `node`, if it entered one."""

    return running_steps.running(node)
