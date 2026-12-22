"""SQLBuild producer identity for a standalone lifecycle."""

from typing import Self

from dagnet.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle as SharedResourceAttemptLifecycle,
)
from dagnet.runtime.observability.main.current_execution_identity import current_execution_identity

from sqlbuild.runtime.observability.main.invocation_scope import invocation_scope


class ResourceAttemptLifecycle(SharedResourceAttemptLifecycle):
    """Let the lifecycle close its temporary SQLBuild invocation alongside its other scopes."""

    def __enter__(self) -> Self:
        if not self._entered and current_execution_identity() is None:
            self._stack.enter_context(invocation_scope())
        super().__enter__()
        return self
