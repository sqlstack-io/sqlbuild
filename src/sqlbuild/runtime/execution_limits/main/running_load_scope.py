"""Mark a SQLLoad run as running statements, so a first Ctrl+C cancels it."""

from __future__ import annotations

from collections.abc import Generator
from contextlib import contextmanager

from sqlbuild.runtime.execution_limits._helpers.running import running_loads


@contextmanager
def running_load_scope() -> Generator[None]:
    """Count a SQLLoad run as running statements while the block runs."""

    with running_loads.held():
        yield
