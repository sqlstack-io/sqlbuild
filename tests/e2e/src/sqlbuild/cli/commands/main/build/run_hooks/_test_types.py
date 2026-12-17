"""Build outcomes used by both adapter suites."""

from dataclasses import dataclass


@dataclass(frozen=True)
class RunHookTestCase:
    description: str
    expected_rows: list[tuple[int, bool]]
