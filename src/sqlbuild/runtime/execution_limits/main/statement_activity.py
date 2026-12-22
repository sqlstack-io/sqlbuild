"""Statement activity that counts a SQLLoad run, so a first Ctrl+C cancels it as SIGTERM does."""

from __future__ import annotations

from dagnet.runtime.execution_limits._helpers.running import running_statements

from sqlbuild.runtime.execution_limits._helpers.running import running_loads


def statement_activity() -> tuple[bool, bool]:
    """Whether a statement has ever run here, and whether one runs now, a SQLLoad run counting."""

    ever, running = running_statements.activity()
    return ever, running or running_loads.any()
