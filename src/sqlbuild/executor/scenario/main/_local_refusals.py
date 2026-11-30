"""Why scenarios cannot run locally."""

from __future__ import annotations

from sqlbuild._native import ScenarioExecutionPlan
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.scenario._helpers.local.execution import (
    local_scenario_refusals as _local_scenario_refusals,
)
from sqlbuild.executor.scenario.models import LocalConversion


def local_scenario_refusals(
    *,
    scenario_plan: ScenarioExecutionPlan,
    adapter: BaseAdapter,
    source_dialect: str | None,
    conversion: LocalConversion,
) -> tuple[dict[str, object], ...]:
    """Why a scenario cannot run locally; empty when it can."""

    return _local_scenario_refusals(
        scenario_plan=scenario_plan,
        adapter=adapter,
        source_dialect=source_dialect,
        conversion=conversion,
    )
