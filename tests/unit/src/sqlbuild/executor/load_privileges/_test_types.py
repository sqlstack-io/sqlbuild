from dataclasses import dataclass

from sqlbuild._native import PlanOutput


@dataclass(frozen=True)
class PlannedDestinationsTestCase:
    description: str
    plan: PlanOutput
    node: str
    expected_destinations: tuple[tuple[str | None, str, str], ...]
