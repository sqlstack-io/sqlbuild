"""Test case types shared by the warehouse adapters' integration tests."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class RunStatementsCancelTestCase:
    """A statement that runs long enough to be found and cancelled while it runs."""

    description: str
    sql: str
    max_seconds: float = 60.0
