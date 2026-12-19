"""Connections running statements under a deadline, so the deadline can cancel them."""

from __future__ import annotations

import threading
from collections.abc import Callable
from typing import Any


class ActiveConnections:
    """Adapters and connections with a statement in flight, counted per connection."""

    def __init__(self) -> None:
        self._connections: dict[int, tuple[Any, Any, int]] = {}
        self._cancelling: dict[int, threading.Thread] = {}
        self._interrupt_cleanup: set[int] = set()
        self._lock: threading.Lock = threading.Lock()
        self._used: bool = False

    def activity(self) -> tuple[bool, bool]:
        """Whether a statement has ever run here, and whether one runs now."""

        return self._used, bool(self._connections)

    def note_used(self) -> None:
        """Count a statement as run here without registering it for cancels."""

        with self._lock:
            self._used = True

    def add(self, *, adapter: Any, connection: Any, interrupt_cleanup: bool = False) -> None:
        with self._lock:
            self._used = True
            if interrupt_cleanup:
                self._interrupt_cleanup.add(id(connection))
            _, _, count = self._connections.get(id(connection), (adapter, connection, 0))
            self._connections[id(connection)] = (adapter, connection, count + 1)

    def remove(self, *, connection: Any) -> None:
        """Wait for this connection's interrupt before rollback, outside the registry lock."""

        pending: threading.Thread | None = None
        with self._lock:
            entry: tuple[Any, Any, int] | None = self._connections.get(id(connection))
            if entry is None:
                return
            adapter, _, count = entry
            if count <= 1:
                del self._connections[id(connection)]
                self._interrupt_cleanup.discard(id(connection))
                pending = self._cancelling.pop(id(connection), None)
            else:
                self._connections[id(connection)] = (adapter, connection, count - 1)
        if pending is not None:
            pending.join()

    def terminate(self, *, cancel: Callable[..., object]) -> None:
        """Send at most one outstanding SIGTERM cancel per connection, outside the registry lock."""

        with self._lock:
            for key, (adapter, connection, _) in self._connections.items():
                previous: threading.Thread | None = self._cancelling.get(key)
                if previous is not None and previous.is_alive():
                    continue
                thread: threading.Thread = threading.Thread(
                    target=cancel,
                    kwargs={"adapter": adapter, "connection": connection},
                    daemon=True,
                )
                self._cancelling[key] = thread
                thread.start()

    def cancel_running[ResultT](
        self, *, cancel: Callable[[Any, Any], ResultT], spare_interrupt_cleanup: bool = False
    ) -> list[ResultT]:
        """Cancel each registered statement under the lock, optionally sparing interrupt cleanup."""

        with self._lock:
            return [
                cancel(adapter, connection)
                for key, (adapter, connection, _) in self._connections.items()
                if not (spare_interrupt_cleanup and key in self._interrupt_cleanup)
            ]
