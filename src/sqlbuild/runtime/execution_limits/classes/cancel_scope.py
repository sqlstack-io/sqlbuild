"""One running step's cancel callbacks, which another thread runs once its work is cancelled."""

from __future__ import annotations

import threading
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from time import monotonic

from sqlbuild.runtime.execution_limits.constants import (
    CANCEL_CALLBACK_FAILED,
    CANCEL_CALLBACK_FAILED_NOTE,
    CANCEL_CALLBACK_RAN,
    CANCEL_CALLBACK_THREAD_PREFIX,
    CANCEL_CLEANUP_OVERRAN_NOTE,
)


class CancelScope:
    """The callbacks `ctx.on_cancel` holds for one step, run newest first on their own thread."""

    def __init__(
        self,
        *,
        node: str,
        grace_seconds: float,
        grace_limit: Callable[[], float | None] | None = None,
        log: Callable[[str, str], None] | None = None,
        on_stopping: Callable[[str, float], None] | None = None,
    ) -> None:
        self.node: str = node
        self.grace_seconds: float = grace_seconds
        self._grace_limit: Callable[[], float | None] | None = grace_limit
        self._log: Callable[[str, str], None] | None = log
        self._on_stopping: Callable[[str, float], None] | None = on_stopping
        self._lock: threading.Lock = threading.Lock()
        self._pending: list[Callable[[], object]] = []
        self._runner: threading.Thread | None = None
        self._calling: bool = False
        self._cancelled_at: float | None = None
        self._ran: bool = False
        self._failure: str | None = None

    @property
    def cancelled(self) -> bool:
        """Whether the step's work was cancelled while it ran."""

        return self._cancelled_at is not None

    @property
    def ran_callbacks(self) -> bool:
        """Whether the cancel started any of the step's callbacks."""

        return self._ran

    @contextmanager
    def on_cancel(self, callback: Callable[[], object]) -> Iterator[None]:
        """Call `callback` if the step is cancelled inside the block, or was before it started.

        A callback the cancel reached stays queued after its block ends, so it still runs.
        """

        with self._lock:
            self._pending.append(callback)
            if self._cancelled_at is not None:
                self._start_runner()
        try:
            yield
        finally:
            with self._lock:
                if self._cancelled_at is None and any(
                    pending is callback for pending in self._pending
                ):
                    self._pending = [
                        pending for pending in self._pending if pending is not callback
                    ]

    def cancel(self) -> None:
        """Start the step's callbacks; the first cancel fixes the deadline, capped by the limit.

        The first cancel that starts callbacks reports the step stopping for its grace.
        """

        limit: float | None = None if self._grace_limit is None else self._grace_limit()
        with self._lock:
            first: bool = self._cancelled_at is None
            if first:
                self._cancelled_at = monotonic()
                if limit is not None:
                    self.grace_seconds = min(self.grace_seconds, limit)
            self._start_runner()
            stopping: bool = first and self._ran
        if stopping and self._on_stopping is not None:
            self._on_stopping(self.node, self.grace_seconds)

    def deadline(self) -> float | None:
        """When the step's grace ends, once it was cancelled."""

        return None if self._cancelled_at is None else self._cancelled_at + self.grace_seconds

    def settle(self) -> str | None:
        """Wait for the callbacks up to the deadline; why external work may still run, if so."""

        runner: threading.Thread | None = self._runner
        deadline: float | None = self.deadline()
        if runner is not None and deadline is not None:
            runner.join(timeout=max(0.0, deadline - monotonic()))
        with self._lock:
            if self._calling:
                return CANCEL_CLEANUP_OVERRAN_NOTE.format(seconds=self.grace_seconds)
            return self._failure

    def _start_runner(self) -> None:
        if not self._pending or self._calling:
            return
        self._ran = True
        self._calling = True
        self._runner = threading.Thread(
            target=self._run,
            name=f"{CANCEL_CALLBACK_THREAD_PREFIX}-{self.node}",
            daemon=True,
        )
        self._runner.start()

    def _run(self) -> None:
        while True:
            with self._lock:
                if not self._pending:
                    self._calling = False
                    return
                callback: Callable[[], object] = self._pending.pop()
            started: float = monotonic()
            try:
                _ = callback()
            except Exception as error:  # noqa: BLE001 - a failed callback is recorded on its node
                detail: str = f"{type(error).__name__}: {error}"
                with self._lock:
                    if self._failure is None:
                        self._failure = CANCEL_CALLBACK_FAILED_NOTE.format(error=detail)
                self._emit("error", CANCEL_CALLBACK_FAILED.format(error=detail))
                continue
            self._emit("info", CANCEL_CALLBACK_RAN.format(seconds=monotonic() - started))

    def _emit(self, level: str, message: str) -> None:
        if self._log is not None:
            self._log(level, message)
