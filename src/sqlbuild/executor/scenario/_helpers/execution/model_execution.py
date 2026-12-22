"""Helpers for executing scenario model groups."""

from __future__ import annotations

import threading
from collections.abc import Callable
from typing import Any

from sqlbuild._native import ModelPlanEntry, ScenarioExecutionPlan
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.types import TablePromotionMode
from sqlbuild.executor.run.models import ModelExecutionResult
from sqlbuild.executor.scenario.exceptions import ScenarioStopRequested
from sqlbuild.executor.scenario.main._execute import execute_scenario_model
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)


def execute_scenario_models(
    *,
    scenario_plan: ScenarioExecutionPlan,
    adapter: BaseAdapter,
    connection: Any,
    run_id: str,
    promotion_mode: TablePromotionMode,
    schema_prepared: bool = False,
    stop_requested: threading.Event | None = None,
    contract_dialect: str | None = None,
    prepare: Callable[..., ModelPlanEntry] | None = None,
) -> tuple[ModelExecutionResult, ...]:
    """Execute scenario model entries in planned dependency order, each `prepare`d first."""

    results: list[ModelExecutionResult] = []
    entry: ModelPlanEntry
    for entry in scenario_plan.model_entries:
        if stop_requested is not None and stop_requested.is_set():
            raise ScenarioStopRequested
        with ResourceAttemptLifecycle(
            resource_id=f"scenario:{scenario_plan.name}:model:{entry.name}",
            resource_kind=str(entry.materialization_type),
            resource_name=entry.name,
            run_id=run_id,
        ) as lifecycle:
            result: ModelExecutionResult = execute_scenario_model(
                scenario_plan=scenario_plan,
                entry=entry if prepare is None else prepare(entry=entry),
                adapter=adapter,
                connection=connection,
                run_id=run_id,
                promotion_mode=promotion_mode,
                schema_prepared=schema_prepared,
                contract_dialect=contract_dialect,
            )
            if result.status == ExecutionStatus.FAILED:
                lifecycle.failed(error_code=result.error_code)
        results.append(result)
        if result.status == ExecutionStatus.FAILED:
            break
    return tuple(results)
