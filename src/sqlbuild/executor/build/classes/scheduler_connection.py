"""The scheduler connection of one build, checked before its uses after the nodes."""

from __future__ import annotations

from typing import Any

from sqlbuild.runtime.execution_limits.classes.connection_recovery import ConnectionRecovery


class SchedulerConnection:
    """The connection the scheduler waits on through the nodes, replaced if it stops responding."""

    def __init__(self, *, connection: Any, recovery: ConnectionRecovery) -> None:
        self.current: Any = connection
        self._recovery: ConnectionRecovery = recovery

    def waiting(self) -> None:
        """Start the idle wait after which the next use probes the connection first."""

        self._recovery.released(self.current)

    def for_use(self) -> Any:
        """The connection for its next use, probed first after a long idle wait."""

        self.current = self._recovery.reused(self.current)
        self._recovery.released(self.current)
        return self.current

    def after_error(self) -> Any:
        """The connection after work on it failed: probed, and replaced if it stopped responding."""

        self._recovery.check_before_reuse(self.current)
        self.current = self._recovery.usable(self.current)
        return self.for_use()

    def close(self) -> None:
        """Close the replacement this build opened, if any; the original belongs to the caller."""

        self._recovery.close_replacements()
