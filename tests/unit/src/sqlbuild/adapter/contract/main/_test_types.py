"""Test case types for adapter contract entrypoints."""

from __future__ import annotations

from collections.abc import Callable
from contextlib import AbstractContextManager
from dataclasses import dataclass

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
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
class CreateRaceTestCase:
    """A statement whose first attempts fail with the errors a session that lost a race sees."""

    description: str
    adapter: Callable[[], BaseAdapter]
    statement: Callable[[BaseAdapter], str]
    errors: tuple[str, ...]
    expected_attempts: int
    expected_outcome: AbstractContextManager[object]


@dataclass(frozen=True)
class WrittenNamePartTestCase:
    description: str
    dialect: str
    stored: str
    expected_written: str
