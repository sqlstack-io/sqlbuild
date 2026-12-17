"""SQL Server connection wrapper."""

import threading
from typing import Any

from sqlbuild.adapter.contract.classes.observed_cursor import ObservedCursor
from sqlbuild.runtime.execution_limits.classes.item_deadline import ItemDeadline
from sqlbuild.runtime.execution_limits.main.current_execution_deadline import (
    current_execution_deadline,
)
from sqlbuild.runtime.execution_limits.models import ExecutionDeadline


class _SqlServerConnection:
    """Expose cursor-based execution and cancellation for SQL Server."""

    def __init__(self, raw_connection: Any, *, table_index: str) -> None:
        self.raw_connection: Any = raw_connection
        self.table_index: str = table_index
        self._running: set[ObservedCursor] = set()
        self._running_lock: threading.Lock = threading.Lock()

    def execute(self, sql: str) -> Any:
        deadline: ExecutionDeadline | ItemDeadline | None = current_execution_deadline()
        if deadline is not None:
            deadline.enforce()
        cursor: ObservedCursor = self.cursor()
        with self._running_lock:
            self._running.add(cursor)
        try:
            cursor.execute(sql)
            # SQL Server can deliver a batch error after an update count.
            while cursor.description is None and cursor.nextset():
                pass
        finally:
            with self._running_lock:
                self._running.remove(cursor)
        return cursor

    def cursor(self) -> ObservedCursor:
        return ObservedCursor(raw_cursor=self.raw_connection.cursor(), adapter="sqlserver")

    def cancel_active_statements(self) -> None:
        """Cancel only cursors that are executing a statement."""

        with self._running_lock:
            running: tuple[ObservedCursor, ...] = tuple(self._running)
        for cursor in running:
            cursor.cancel()

    def close(self) -> None:
        self.raw_connection.close()
