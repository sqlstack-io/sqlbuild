"""Register a statement's connection with the deadlines that may need to cancel it."""

from __future__ import annotations

from collections.abc import Generator
from contextlib import contextmanager
from typing import Any

from sqlbuild._native import CommandTerminated, termination_requested
from sqlbuild.runtime.execution_limits._helpers.context import (
    current_bookkeeping_context,
    current_interrupt_cleanup_context,
    current_invocation_connections_context,
    current_item_deadline_context,
)
from sqlbuild.runtime.execution_limits._helpers.running import running_statements, running_steps
from sqlbuild.runtime.execution_limits.classes.active_connections import ActiveConnections
from sqlbuild.runtime.execution_limits.classes.item_deadline import ItemDeadline


@contextmanager
def tracked_statement_connection(*, adapter: Any, connection: Any) -> Generator[None]:
    """Record a statement on `connection` for deadlines and, unless bookkeeping, for cancels."""

    bookkeeping: bool = current_bookkeeping_context.get()
    if bookkeeping:
        running_statements.note_used()
    registries: list[ActiveConnections] = [] if bookkeeping else [running_statements]
    invocation: ActiveConnections | None = current_invocation_connections_context.get()
    if invocation is not None:
        registries.append(invocation)
    deadline: ItemDeadline | None = current_item_deadline_context.get()
    if deadline is not None:
        registries.extend(enclosing.connections for enclosing in deadline.chain())
    interrupt_cleanup: bool = current_interrupt_cleanup_context.get()
    for registry in registries:
        registry.add(
            adapter=adapter,
            connection=connection,
            interrupt_cleanup=interrupt_cleanup and registry is running_statements,
        )
    try:
        if not bookkeeping and termination_requested():
            running_steps.cancel()
            raise CommandTerminated("terminated by SIGTERM")
        yield
    finally:
        for registry in registries:
            registry.remove(connection=connection)
