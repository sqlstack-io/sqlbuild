"""Local scenario run entrypoint."""

from __future__ import annotations

from pathlib import Path

from sqlbuild._native import ScenarioExecutionPlan
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.types import TablePromotionMode
from sqlbuild.executor.scenario._helpers.local.execution import (
    execute_local_scenario_run as _execute_local_scenario_run,
)
from sqlbuild.executor.scenario.classes.running_scenarios import RunningScenarios
from sqlbuild.executor.scenario.models import LocalConversion, ScenarioRunResult
from sqlbuild.runtime.execution_limits.models import ItemTimeoutPolicy


def execute_local_scenario_run(
    *,
    project_dir: Path,
    scenario_plan: ScenarioExecutionPlan,
    adapter: BaseAdapter,
    promotion_mode: TablePromotionMode,
    source_dialect: str | None,
    running: RunningScenarios | None = None,
    conversion: LocalConversion | None = None,
    timeout: ItemTimeoutPolicy | None = None,
) -> ScenarioRunResult:
    """Run one scenario locally against a run-scoped DuckDB database."""

    return _execute_local_scenario_run(
        project_dir=project_dir,
        scenario_plan=scenario_plan,
        adapter=adapter,
        promotion_mode=promotion_mode,
        source_dialect=source_dialect,
        running=running,
        conversion=conversion,
        timeout=timeout,
    )
