"""Test case types for the shared E2E command helpers."""

from __future__ import annotations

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
class DeclaredNullabilityE2ETestCase:
    """Builds of a model with declared columns, and the nullability the warehouse stores."""

    description: str
    materialized: str
    contract: str
    builds: tuple[tuple[str, str], ...]
    expected_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_nullable: tuple[tuple[str, bool], ...]


@dataclass(frozen=True)
class RepeatedUniqueKeyE2ETestCase:
    """Two builds of an incremental model, with rows reloaded into its source between them.

    Rows are `(id, loaded_at, updated_at, amount)`; the stored rows are `(id, updated_at, amount)`.
    """

    description: str
    strategy: str
    initial_rows: str
    loaded_rows: str
    second_command: tuple[str, ...]
    expected_second_exit_code: int
    expected_fragments: tuple[str, ...]
    expected_rows: tuple[tuple[object, ...], ...]
