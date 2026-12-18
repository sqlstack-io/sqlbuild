"""Connection lifecycle mixin for adapter implementations."""

from __future__ import annotations

import contextlib
from abc import ABC, abstractmethod
from collections.abc import Generator
from typing import Any, ClassVar

from sqlbuild._native import CommandTerminated, termination_requested
from sqlbuild.adapter.contract.main._attribute_failed_sql import attribute_failed_sql
from sqlbuild.adapter.contract.models import QueryResult
from sqlbuild.runtime.execution_limits.exceptions import (
    ExecutionDurationLimitError,
    ItemTimeoutError,
)
from sqlbuild.runtime.execution_limits.main.bookkeeping_statements import bookkeeping_statements
from sqlbuild.runtime.execution_limits.main.enforce_execution_deadline import (
    enforce_execution_deadline,
)
from sqlbuild.runtime.execution_limits.main.execution_deadlines_suspended import (
    execution_deadlines_suspended,
)
from sqlbuild.runtime.execution_limits.main.tracked_statement_connection import (
    tracked_statement_connection,
)
from sqlbuild.runtime.observability.classes.statement_lifecycle import StatementLifecycle

_TERMINATED_MESSAGE: str = "terminated by SIGTERM"


class ConnectionMixin(ABC):
    """Manages adapter connection lifecycle and transaction control."""

    adapter_name: ClassVar[str]

    @abstractmethod
    def connect(self, config: dict[str, Any]) -> Any:
        """Open and return a connection using the provided configuration."""
        ...

    def execute(self, *, connection: Any, sql: str) -> Any:
        """Execute SQL through the framework-owned statement lifecycle."""

        with StatementLifecycle(adapter=self.adapter_name, sql=sql, intent="execute") as lifecycle:
            try:
                enforce_execution_deadline()
                with tracked_statement_connection(adapter=self, connection=connection):
                    result: Any = self._execute(connection=connection, sql=sql)
            except Exception as error:
                if termination_requested():
                    raise CommandTerminated(_TERMINATED_MESSAGE) from error
                try:
                    enforce_execution_deadline(after_failure=True)
                except (ExecutionDurationLimitError, ItemTimeoutError) as deadline_error:
                    raise deadline_error from error
                attributed_error: Exception = attribute_failed_sql(error=error, sql=sql)
                if attributed_error is error:
                    raise
                raise attributed_error from error
            lifecycle.completed(affected_rows=self.affected_row_count(cursor=result))
            return result

    @abstractmethod
    def _execute(self, *, connection: Any, sql: str) -> Any:
        """Execute one statement using the backend driver."""
        ...

    @abstractmethod
    def query(self, *, connection: Any, sql: str, limit: int | None) -> QueryResult:
        """Execute SQL and normalize row-returning results for CLI display."""
        ...

    def affected_row_count(self, *, cursor: Any) -> int | None:
        """Return the row count affected by the last DML statement, if known."""

        raw: object = getattr(cursor, "rowcount", None)
        if not isinstance(raw, int) or raw < 0:
            return None
        return raw

    @abstractmethod
    def close(self, connection: Any) -> None:
        """Close the given connection."""
        ...

    def begin(self, connection: Any) -> None:
        """Begin a transaction."""
        self.execute(connection=connection, sql="BEGIN")

    def commit(self, connection: Any) -> None:
        """Commit the current transaction."""
        self.execute(connection=connection, sql="COMMIT")

    def rollback(self, connection: Any) -> None:
        """Roll back the current transaction."""
        self.execute(connection=connection, sql="ROLLBACK")

    @contextlib.contextmanager
    def transaction(self, connection: Any) -> Generator[None]:
        """Context manager for a begin/commit/rollback boundary; nested use joins the outer one."""
        open_transactions: set[int] = self.__dict__.setdefault("_open_transaction_ids", set())
        if not self.supports_transactions() or id(connection) in open_transactions:
            yield
            return
        self.begin(connection)
        open_transactions.add(id(connection))
        try:
            yield
            open_transactions.discard(id(connection))
            self.commit(connection)
        except BaseException:
            open_transactions.discard(id(connection))
            with execution_deadlines_suspended(), bookkeeping_statements():
                self.rollback(connection)
            raise

    def supports_transactions(self) -> bool:
        """Return whether this adapter supports explicit transactions."""
        return True
