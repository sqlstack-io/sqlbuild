from dataclasses import dataclass

from sqlbuild._native import PlanOutput
from sqlbuild.adapter.contract.models import LoadDestination
from sqlbuild.adapter.contract.types import LoadPrivilege


@dataclass(frozen=True)
class PlannedDestinationsTestCase:
    description: str
    plan: PlanOutput
    node: str
    expected_destinations: tuple[tuple[str | None, str, str], ...]


@dataclass(frozen=True)
class SinkNeedsTestCase:
    description: str
    kind: str
    write_strategy: str | None
    reload: bool
    cursor: bool
    expected_needs: frozenset[LoadPrivilege] | None


@dataclass(frozen=True)
class SinkDestinationsTestCase:
    description: str
    reload: bool
    expected_destinations: dict[str, dict[str, tuple[LoadDestination, ...]]]


@dataclass(frozen=True)
class RefuseUnwritableSinksTestCase:
    description: str
    readable: frozenset[str]
    expected_refusals: dict[str, tuple[str | None, str | None]]
    expected_connected: tuple[str, ...]


@dataclass(frozen=True)
class CheckingAdapterTestCase:
    description: str
    kind: str | None
    expected_checks: bool


@dataclass(frozen=True)
class SnowflakeSinkVerdictTestCase:
    description: str
    write_strategy: str
    reload: bool
    cursor: bool
    grants: tuple[str, ...]
    owner: str
    expected_missing: tuple[LoadPrivilege, ...]
