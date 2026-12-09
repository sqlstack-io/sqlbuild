"""Test case types for adapter contract entrypoints."""

from __future__ import annotations

from dataclasses import dataclass

from sqlbuild.adapter.contract.types import RelationReadStatus


@dataclass(frozen=True)
class SameViewDefinitionTestCase:
    description: str
    definition: str
    sql: str
    expected_match: bool


@dataclass(frozen=True)
class RelationProbeClassificationTestCase:
    description: str
    adapter_name: str
    errors: tuple[Exception, ...]
    expected_status: RelationReadStatus | None
    expected_role: str | None = None
    role: str | None = None


@dataclass(frozen=True)
class ColumnNameKeyTestCase:
    """One declared or listed column name and the key it matches by."""

    description: str
    name: str
    expected_key: str


@dataclass(frozen=True)
class StopRunStatementsTestCase:
    """What a warehouse lists on each look, and the cancellation the check reports."""

    description: str
    listings: tuple[tuple[str, ...], ...]
    expected_confirmed: bool
    expected_cancelled: tuple[str, ...]
    expected_reason: str | None
    run_id: str = "0193f1d2-orders-run"
    list_error: Exception | None = None
