"""Scenario model graph execution."""

from __future__ import annotations

from dataclasses import replace
from typing import Any

from sqlbuild._native import MaterializationType, ModelPlanEntry, PlanAction, ScenarioExecutionPlan
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.types import TablePromotionMode
from sqlbuild.executor.run.main._execute import execute_table_entry, execute_view_entry
from sqlbuild.executor.run.models import ModelExecutionResult, ModelMaterializationContext
from sqlbuild.executor.scenario.constants import SCENARIO_EXEC_MODEL_FAILED
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.types import ExecutionStatus


def execute_scenario_model(
    *,
    scenario_plan: ScenarioExecutionPlan,
    entry: ModelPlanEntry,
    adapter: BaseAdapter,
    connection: Any,
    run_id: str,
    promotion_mode: TablePromotionMode,
    schema_prepared: bool = False,
    contract_dialect: str | None = None,
) -> ModelExecutionResult:
    """Execute one scenario model entry against scenario-scoped relations."""

    if (
        entry.action == PlanAction.CUSTOM
        or entry.materialization_type == MaterializationType.CUSTOM
    ):
        return failed_result(
            ModelExecutionResult,
            reason=(
                f"scenario '{scenario_plan.name}' model '{entry.name}' uses unsupported "
                "custom materialization"
            ),
            code=SCENARIO_EXEC_MODEL_FAILED,
            model_name=entry.name,
            error_help="Custom materializations are not supported in scenario runs yet.",
        )

    if (
        entry.materialization_type == MaterializationType.VIEW
        or entry.action == PlanAction.CREATE_VIEW
    ):
        return _with_scenario_model_error_code(
            execute_view_entry(
                context=ModelMaterializationContext(
                    entry=entry,
                    adapter=adapter,
                    connection=connection,
                    model_locations=scenario_plan.relation_plan.model_locations,
                    seed_locations=scenario_plan.relation_plan.seed_locations,
                    source_map=scenario_plan.relation_plan.source_map,
                    python_source_read_map=scenario_plan.relation_plan.source_map,
                    model_audits=(),
                    run_id=run_id,
                    query_change_tracking=False,
                    hook_functions=scenario_plan.hook_functions,
                    schema_prepared=schema_prepared,
                )
            )
        )

    table_entry: ModelPlanEntry = entry
    if entry.materialization_type == MaterializationType.INCREMENTAL:
        table_entry = replace(entry, action=PlanAction.CREATE_TABLE)

    return _with_scenario_model_error_code(
        execute_table_entry(
            context=ModelMaterializationContext(
                entry=table_entry,
                adapter=adapter,
                connection=connection,
                model_locations=scenario_plan.relation_plan.model_locations,
                seed_locations=scenario_plan.relation_plan.seed_locations,
                source_map=scenario_plan.relation_plan.source_map,
                python_source_read_map=scenario_plan.relation_plan.source_map,
                model_audits=(),
                run_id=run_id,
                query_change_tracking=False,
                hook_functions=scenario_plan.hook_functions,
                schema_prepared=schema_prepared,
                contract_dialect=contract_dialect,
            ),
            declared_columns=entry.declared_columns,
            promotion_mode=promotion_mode,
        )
    )


def _with_scenario_model_error_code(result: ModelExecutionResult) -> ModelExecutionResult:
    if result.status != ExecutionStatus.FAILED:
        return result
    return failed_result(
        result,
        reason=f"scenario model '{result.model_name}' failed: {result.error_message}"
        if result.error_message is not None
        else f"scenario model '{result.model_name}' failed",
        code=result.error_code or SCENARIO_EXEC_MODEL_FAILED,
        error_help=result.error_help
        or "Rerun with --retain to inspect scenario-owned relations and generated SQL.",
    )
