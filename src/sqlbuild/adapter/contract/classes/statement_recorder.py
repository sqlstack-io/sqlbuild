"""Mutable SQL statement lifecycle recorder."""

from __future__ import annotations

import threading
from collections.abc import Callable, Iterable

from sqlbuild.adapter.contract.models import LifeCycleEvent
from sqlbuild.adapter.contract.types import LifeCycleEventKind, LogLevel


class StatementRecorder:
    """Mutable recorder for runtime lifecycle events."""

    def __init__(
        self,
        events: list[LifeCycleEvent] | None = None,
        on_log: Callable[[LogLevel, str], None] | None = None,
    ) -> None:
        self.events = events if events is not None else []
        self.on_log: Callable[[LogLevel, str], None] | None = on_log
        self._log_lock: threading.Lock = threading.Lock()
        self.created_rows: int | None = None
        """Rows the driver reported the latest `create_table_as` statement wrote, if any."""

    def record(self, statement: str) -> None:
        self.events.append(LifeCycleEvent(kind=LifeCycleEventKind.SQL, content=statement))

    def record_many(self, statements: Iterable[str]) -> None:
        statement: str
        for statement in statements:
            self.events.append(LifeCycleEvent(kind=LifeCycleEventKind.SQL, content=statement))

    def record_created_rows(self, rows: int | None) -> None:
        """Keep the rows the driver reported the latest `create_table_as` statement wrote."""

        self.created_rows = rows

    def log(self, *, message: str, level: LogLevel | None = None) -> None:
        """Keep the line; a `ctx.log` line also goes to `on_log` at once, in the order kept."""

        with self._log_lock:
            self.events.append(
                LifeCycleEvent(kind=LifeCycleEventKind.LOG, content=message, level=level)
            )
            if level is not None and self.on_log is not None:
                self.on_log(level, message)

    def snapshot(self) -> tuple[LifeCycleEvent, ...]:
        return tuple(self.events)
