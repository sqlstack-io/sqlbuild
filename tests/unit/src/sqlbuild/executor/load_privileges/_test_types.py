from dataclasses import dataclass

from sqlbuild._native import PlanOutput
from sqlbuild.adapter.contract.types import LoadPrivilege


@dataclass(frozen=True)
class PlannedDestinationsTestCase:
    description: str
    plan: PlanOutput
    node: str
    expected_destinations: tuple[tuple[str | None, str, str], ...]


@dataclass(frozen=True)
class SinkDestinationsTestCase:
    description: str
    write_strategy: str | None
    reload: bool
    expected_needs: frozenset[LoadPrivilege]


@dataclass(frozen=True)
class CheckingAdapterTestCase:
    description: str
    kind: str | None
    expected_checks: bool
