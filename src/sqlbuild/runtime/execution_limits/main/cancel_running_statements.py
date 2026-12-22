"""Cancel every statement the process is running, as a termination request does."""

from __future__ import annotations

from dagnet.runtime.execution_limits.main.cancel_running_statements import (
    cancel_running_statements as cancel_active,
)

from sqlbuild._native import termination_requested


def cancel_running_statements(*, first_interrupt: bool = False) -> None:
    """Start step cancel callbacks, then cancel statements; a first interrupt spares its cleanup."""

    _ = cancel_active(first_interrupt=first_interrupt, termination_requested=termination_requested)
