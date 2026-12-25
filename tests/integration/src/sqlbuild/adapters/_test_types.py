from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class WarehouseUnavailableTestCase:
    """A warehouse test file run where its container can't start, and how pytest reports it."""

    description: str
    test_file: str
    in_ci: str
    expected_outcomes: frozenset[str]
    expected_reason: str
