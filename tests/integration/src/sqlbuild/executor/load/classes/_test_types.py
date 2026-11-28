"""Test case types for the loader context's typing."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class LoaderContextTypingTestCase:
    """A loader body annotated with `ctx: LoaderContext`, and the diagnostics `ty` reports on it."""

    description: str
    body: str
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
