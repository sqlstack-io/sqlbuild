"""Test case types for the shared E2E command helpers."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass


@dataclass(frozen=True)
class HangDumpTestCase:
    """A Python command that never finishes and what its hang report must show."""

    description: str
    script: str
    expected_fragments: tuple[str, ...]


@dataclass(frozen=True)
class FinishedCommandTestCase:
    """A Python command that finishes and the result the helper must return for it."""

    description: str
    script: str
    input_text: str | None
    expected_result: tuple[int, str, str]


@dataclass(frozen=True)
class RepeatedKeyBuildE2ETestCase:
    """Two builds of one incremental model whose second batch may repeat a key."""

    description: str
    header: str
    first_rows: str
    second_rows: str
    second_flags: tuple[str, ...]
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class RepeatedKeyWarehouse:
    """A warehouse to run the repeated-key builds on: its project, raw table and SQL access."""

    project_toml: str
    source_schema: str
    raw_relation: str
    target_relation: str
    create_raw_orders: str
    execute: Callable[[str], None]
    rows: Callable[[str], tuple[tuple[object, ...], ...]]
