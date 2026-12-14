"""Helpers for running a planned scenario."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import ScenarioExecutionPlan, ScenarioRelationMap
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.build.models import SeedExecutionResult
from sqlbuild.executor.run.models import ModelExecutionResult
from sqlbuild.executor.scenario._helpers.execution.interrupts import (
    cleanup_interrupted_scenarios,
)
from sqlbuild.executor.scenario._helpers.execution.model_execution import execute_scenario_models
from sqlbuild.executor.scenario._helpers.lifecycle.expectations import (
    execute_scenario_assertion_expectations,
    execute_scenario_expected_expectations,
)
from sqlbuild.executor.scenario._helpers.lifecycle.failures import first_failure_details
from sqlbuild.executor.scenario._helpers.lifecycle.fixtures import (
    execute_scenario_fixtures,
    execute_scenario_seed_entries,
)
from sqlbuild.executor.scenario.classes.scenario_interrupts import ScenarioInterrupts
from sqlbuild.executor.scenario.constants import SCENARIO_EXEC_CLEANUP_FAILED
from sqlbuild.executor.scenario.exceptions import ScenarioStopRequested
from sqlbuild.executor.scenario.main._cleanup import execute_scenario_cleanup
from sqlbuild.executor.scenario.models import (
    ScenarioAssertionExpectationExecutionResult,
    ScenarioCleanupExecutionResult,
    ScenarioExpectedExpectationExecutionResult,
    ScenarioFailureDetails,
    ScenarioFixtureExecutionResult,
    ScenarioRunOptions,
    ScenarioRunResult,
    ScenarioStepResults,
)
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.runtime.execution_limits.main.execution_deadlines_suspended import (
    execution_deadlines_suspended,
)
from sqlbuild.runtime.observability.classes.operation_lifecycle import OperationLifecycle

_STEP_FAILED_MESSAGE: str = "scenario step failed"


def execute_scenario_run_steps(
    *,
    scenario_plan: ScenarioExecutionPlan,
    adapter: BaseAdapter,
    connection: Any,
    run_id: str,
    retain: bool,
    options: ScenarioRunOptions,
) -> ScenarioRunResult:
    """Execute a planned scenario and apply cleanup policy."""

    with OperationLifecycle(operation_kind="scenario", operation_name="scenario_execution"):
        try:
            return _execute_scenario_run_steps(
                scenario_plan=scenario_plan,
                adapter=adapter,
                connection=connection,
                run_id=run_id,
                retain=retain,
                options=options,
            )
        except BaseException as error:
            if isinstance(error, (KeyboardInterrupt, ScenarioStopRequested)):
                options.interrupts.announce_stop()
            if not retain:
                with execution_deadlines_suspended():
                    cleanup_interrupted_scenarios(
                        scenario_plans=(scenario_plan,),
                        adapter=adapter,
                        connection=connection,
                        interrupts=options.interrupts,
                    )
            raise


def _execute_scenario_run_steps(
    *,
    scenario_plan: ScenarioExecutionPlan,
    adapter: BaseAdapter,
    connection: Any,
    run_id: str,
    retain: bool,
    options: ScenarioRunOptions,
) -> ScenarioRunResult:
    _raise_if_stop_requested(options)
    prepare_result: ScenarioCleanupExecutionResult = execute_scenario_cleanup(
        scenario_plan=scenario_plan,
        adapter=adapter,
        connection=connection,
    )
    if prepare_result.status == ExecutionStatus.FAILED:
        return _scenario_failure(
            scenario_name=scenario_plan.name,
            relation_map=scenario_plan.relation_plan.relation_map,
            retained=retain,
            prepare_cleanup_result=prepare_result,
            error_code=prepare_result.error_code,
            error_help=prepare_result.error_help,
            error_message=prepare_result.error_message,
        )

    _raise_if_stop_requested(options)
    schema_prepared: bool = options.prepared_schemas is not None and (
        options.prepared_schemas.ensure(
            scenario_plan=scenario_plan, adapter=adapter, connection=connection
        )
    )
    fixture_results: tuple[ScenarioFixtureExecutionResult, ...] = execute_scenario_fixtures(
        scenario_name=scenario_plan.name,
        fixture_plans=scenario_plan.fixture_plans,
        adapter=adapter,
        connection=connection,
        schema_prepared=schema_prepared,
    )
    if _has_failed(fixture_results):
        return _finish_scenario(
            scenario_plan=scenario_plan,
            interrupts=options.interrupts,
            adapter=adapter,
            connection=connection,
            retain=retain,
            prepare_cleanup_result=prepare_result,
            results=ScenarioStepResults(fixture_results=fixture_results),
            failure=first_failure_details(
                results=fixture_results, fallback_message=_STEP_FAILED_MESSAGE
            ),
        )

    _raise_if_stop_requested(options)
    seed_results: tuple[SeedExecutionResult, ...] = execute_scenario_seed_entries(
        scenario_name=scenario_plan.name,
        seed_entries=scenario_plan.seed_entries,
        adapter=adapter,
        connection=connection,
        run_id=run_id,
    )
    if _has_failed(seed_results):
        return _finish_scenario(
            scenario_plan=scenario_plan,
            interrupts=options.interrupts,
            adapter=adapter,
            connection=connection,
            retain=retain,
            prepare_cleanup_result=prepare_result,
            results=ScenarioStepResults(
                fixture_results=fixture_results,
                seed_results=seed_results,
            ),
            failure=first_failure_details(
                results=seed_results, fallback_message=_STEP_FAILED_MESSAGE
            ),
        )

    _raise_if_stop_requested(options)
    model_results: tuple[ModelExecutionResult, ...] = execute_scenario_models(
        scenario_plan=scenario_plan,
        adapter=adapter,
        connection=connection,
        run_id=run_id,
        promotion_mode=options.promotion_mode,
        schema_prepared=schema_prepared,
        stop_requested=options.interrupts.stop_requested,
    )
    if _has_failed(model_results):
        return _finish_scenario(
            scenario_plan=scenario_plan,
            interrupts=options.interrupts,
            adapter=adapter,
            connection=connection,
            retain=retain,
            prepare_cleanup_result=prepare_result,
            results=ScenarioStepResults(
                fixture_results=fixture_results,
                seed_results=seed_results,
                model_results=model_results,
            ),
            failure=first_failure_details(
                results=model_results, fallback_message=_STEP_FAILED_MESSAGE
            ),
        )

    _raise_if_stop_requested(options)
    expected_results: tuple[ScenarioExpectedExpectationExecutionResult, ...]
    expected_results = execute_scenario_expected_expectations(
        scenario_plan=scenario_plan,
        adapter=adapter,
        connection=connection,
    )
    _raise_if_stop_requested(options)
    assertion_results: tuple[ScenarioAssertionExpectationExecutionResult, ...]
    assertion_results = execute_scenario_assertion_expectations(
        scenario_plan=scenario_plan,
        adapter=adapter,
        connection=connection,
    )
    return _finish_scenario(
        scenario_plan=scenario_plan,
        interrupts=options.interrupts,
        adapter=adapter,
        connection=connection,
        retain=retain,
        prepare_cleanup_result=prepare_result,
        results=ScenarioStepResults(
            fixture_results=fixture_results,
            seed_results=seed_results,
            model_results=model_results,
            expected_results=expected_results,
            assertion_results=assertion_results,
        ),
        failure=first_failure_details(
            results=(*expected_results, *assertion_results),
            fallback_message=_STEP_FAILED_MESSAGE,
        ),
    )


def _finish_scenario(
    *,
    scenario_plan: ScenarioExecutionPlan,
    interrupts: ScenarioInterrupts,
    adapter: BaseAdapter,
    connection: Any,
    retain: bool,
    prepare_cleanup_result: ScenarioCleanupExecutionResult,
    results: ScenarioStepResults | None = None,
    failure: ScenarioFailureDetails | None = None,
) -> ScenarioRunResult:
    resolved_results: ScenarioStepResults = (
        results if results is not None else ScenarioStepResults()
    )
    resolved_failure: ScenarioFailureDetails = (
        failure if failure is not None else ScenarioFailureDetails()
    )
    error_code: str | None = resolved_failure.error_code
    error_help: str | None = resolved_failure.error_help
    error_message: str | None = resolved_failure.error_message
    cleanup_result: ScenarioCleanupExecutionResult | None = None
    if interrupts.stop_requested.is_set():
        interrupts.announce_stop()
    if not retain and not interrupts.abandoned.is_set():
        with execution_deadlines_suspended(), interrupts.cleanup_statements():
            cleanup_result = execute_scenario_cleanup(
                scenario_plan=scenario_plan,
                adapter=adapter,
                connection=connection,
            )
        if cleanup_result.status == ExecutionStatus.FAILED:
            if error_code is None:
                error_code = cleanup_result.error_code or SCENARIO_EXEC_CLEANUP_FAILED
                error_help = cleanup_result.error_help
            cleanup_error: str = cleanup_result.error_message or "scenario cleanup failed"
            if error_message is None:
                error_message = f"Cleanup failed: {cleanup_error}"
            else:
                error_message = f"{error_message}\nCleanup failed: {cleanup_error}"
    result: ScenarioRunResult = ScenarioRunResult(
        scenario_name=scenario_plan.name,
        status=ExecutionStatus.SUCCESS,
        retained=retain,
        relation_map=scenario_plan.relation_plan.relation_map,
        fixture_results=resolved_results.fixture_results,
        seed_results=resolved_results.seed_results,
        model_results=resolved_results.model_results,
        expected_results=resolved_results.expected_results,
        assertion_results=resolved_results.assertion_results,
        prepare_cleanup_result=prepare_cleanup_result,
        cleanup_result=cleanup_result,
    )
    if error_message is None:
        return result
    return failed_result(result, reason=error_message, code=error_code, error_help=error_help)


def _scenario_failure(
    *,
    scenario_name: str,
    relation_map: ScenarioRelationMap | None,
    retained: bool,
    error_message: str | None,
    prepare_cleanup_result: ScenarioCleanupExecutionResult | None = None,
    error_code: str | None = None,
    error_help: str | None = None,
) -> ScenarioRunResult:
    return failed_result(
        ScenarioRunResult,
        reason=error_message or "scenario preparation cleanup failed without a message",
        code=error_code,
        scenario_name=scenario_name,
        retained=retained,
        relation_map=relation_map,
        prepare_cleanup_result=prepare_cleanup_result,
        error_help=error_help,
    )


def _raise_if_stop_requested(options: ScenarioRunOptions) -> None:
    if options.interrupts.stop_requested.is_set():
        raise ScenarioStopRequested


def _has_failed(results: tuple[object, ...]) -> bool:
    return any(getattr(result, "status", None) == ExecutionStatus.FAILED for result in results)
