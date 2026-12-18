"""Cancel every statement the process is running, as a termination request does."""

from __future__ import annotations

from sqlbuild.runtime.execution_limits._helpers.cancellation import cancel_connection
from sqlbuild.runtime.execution_limits._helpers.running import running_statements, running_steps


def cancel_running_statements(*, first_interrupt: bool = False) -> None:
    """Start each running Python step's cancel callbacks, then cancel each in-flight statement; a first interrupt spares the cleanup it already started."""

    running_steps.cancel()
    _ = running_statements.cancel_running(
        cancel=lambda adapter, connection: cancel_connection(
            adapter=adapter, connection=connection
        ),
        spare_interrupt_cleanup=first_interrupt,
    )
