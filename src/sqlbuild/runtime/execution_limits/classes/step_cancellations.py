"""The cancel scopes of the steps running in this process, which one cancel starts together."""

from __future__ import annotations

import threading

from sqlbuild.runtime.execution_limits.classes.cancel_scope import CancelScope


class StepCancellations:
    """Live steps' scopes; a cancel reaches each step running then, never one that starts later."""

    def __init__(self) -> None:
        self._lock: threading.Lock = threading.Lock()
        self._scopes: list[CancelScope] = []

    def enter(self, scope: CancelScope) -> None:
        with self._lock:
            self._scopes.append(scope)

    def leave(self, scope: CancelScope) -> None:
        with self._lock:
            self._scopes = [live for live in self._scopes if live is not scope]

    def running(self, node: str) -> CancelScope | None:
        """The scope of the running step `node`, if it has entered one."""

        with self._lock:
            return next((scope for scope in self._scopes if scope.node == node), None)

    def cancel(self) -> None:
        """Start every running step's callbacks; calling it again changes no deadline."""

        with self._lock:
            scopes: list[CancelScope] = list(self._scopes)
        for scope in scopes:
            scope.cancel()
