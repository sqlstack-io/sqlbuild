"""Register a statement's connection with the deadlines that may need to cancel it."""

from __future__ import annotations

from contextlib import AbstractContextManager
from typing import Any

from dagnet.runtime.execution_limits.main.tracked_statement_connection import (
    tracked_statement_connection as track_connection,
)

from sqlbuild._native import CommandTerminated, termination_requested


def tracked_statement_connection(*, adapter: Any, connection: Any) -> AbstractContextManager[None]:
    """Record a statement on `connection` for deadlines and, unless bookkeeping, for cancels."""

    return track_connection(
        adapter=adapter,
        connection=connection,
        termination_requested=termination_requested,
        terminated=CommandTerminated,
    )
