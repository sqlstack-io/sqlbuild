"""Mark the cleanup a handled first interrupt starts, which its late cancel must not cut short."""

from __future__ import annotations

from collections.abc import Generator
from contextlib import contextmanager
from contextvars import Token

from sqlbuild.runtime.execution_limits._helpers.context import current_interrupt_cleanup_context


@contextmanager
def interrupt_cleanup_statements() -> Generator[None]:
    """Spare statements run inside from a first interrupt's cancel; termination still cancels."""

    token: Token[bool] = current_interrupt_cleanup_context.set(True)
    try:
        yield
    finally:
        current_interrupt_cleanup_context.reset(token)
