"""Check connections a deadline, a failed node or a long idle wait left in doubt before reuse."""

from __future__ import annotations

import logging
import threading
import time
from collections.abc import Callable
from typing import Any

from sqlbuild.runtime.execution_limits import constants
from sqlbuild.runtime.execution_limits._helpers.interrupted import interrupted_connections
from sqlbuild.runtime.execution_limits.constants import CONNECTION_PROBE_SQL
from sqlbuild.runtime.execution_limits.main.execution_deadlines_suspended import (
    execution_deadlines_suspended,
)

_LOGGER: logging.Logger = logging.getLogger("sqlbuild.execution")


class ConnectionRecovery:
    """Probe each connection in doubt, roll it back if needed, and replace it if still broken."""

    def __init__(self, *, adapter: Any, connect: Callable[[], Any]) -> None:
        self._adapter: Any = adapter
        self._connect: Callable[[], Any] = connect
        self._replacements: list[Any] = []
        self._broken: set[int] = set()
        self._idle_since: dict[int, float] = {}
        self._lock: threading.Lock = threading.Lock()

    def check_before_reuse(self, connection: Any) -> None:
        """Probe `connection` before its next use, as a node's error may have left it unusable."""

        interrupted_connections.mark(connection)

    def released(self, connection: Any) -> None:
        """Start `connection`'s idle wait, so a long one gets it probed before reuse."""

        with self._lock:
            self._idle_since[id(connection)] = time.monotonic()

    def reused(self, connection: Any) -> Any:
        """`connection` for its next use, checked as `usable` does after a long idle wait.

        A network path or server can drop a connection that sends nothing for a while, so one
        unused for `IDLE_CONNECTION_PROBE_SECONDS` is checked before it fails the work handed it.
        """

        with self._lock:
            idle_since: float | None = self._idle_since.pop(id(connection), None)
        if (
            idle_since is None
            or time.monotonic() - idle_since < constants.IDLE_CONNECTION_PROBE_SECONDS
        ):
            return connection
        self.check_before_reuse(connection)
        return self.usable(connection)

    def usable(self, connection: Any) -> Any:
        """`connection` if healthy, else a replacement, else the original kept marked broken."""

        interrupted: bool = interrupted_connections.take(connection)
        with self._lock:
            broken: bool = id(connection) in self._broken
        if not interrupted and not broken:
            return connection
        with execution_deadlines_suspended():
            if self._responds(connection):
                self._forget_broken(connection)
                return connection
            try:
                self._adapter.rollback(connection)
            except Exception as error:
                _LOGGER.debug("rollback of an unresponsive connection failed: %s", error)
            if self._responds(connection):
                self._forget_broken(connection)
                return connection
        try:
            replacement: Any = self._connect()
        except Exception as error:
            with self._lock:
                self._broken.add(id(connection))
            _LOGGER.warning(
                "A warehouse connection that stopped responding could not be replaced (%s); "
                "work that uses it will fail",
                error,
            )
            return connection
        _LOGGER.warning("A warehouse connection that stopped responding was replaced")
        self._forget_broken(connection)
        with self._lock:
            self._replacements.append(replacement)
        return replacement

    def close_replacements(self) -> None:
        """Close the connections this recovery opened; the originals are closed by their owner."""

        with self._lock:
            replacements: list[Any] = list(self._replacements)
            self._replacements.clear()
        for replacement in replacements:
            try:
                self._adapter.close(replacement)
            except Exception as error:
                _LOGGER.debug("closing a replacement connection failed: %s", error)

    def _forget_broken(self, connection: Any) -> None:
        with self._lock:
            self._broken.discard(id(connection))

    def _responds(self, connection: Any) -> bool:
        try:
            _ = self._adapter.execute(connection=connection, sql=CONNECTION_PROBE_SQL)
        except Exception as error:
            _LOGGER.debug("connection probe failed: %s", error)
            return False
        return True
