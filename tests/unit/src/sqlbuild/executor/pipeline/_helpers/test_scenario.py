"""Tests for scenario execution pipeline helpers."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest

from sqlbuild._native import (
    CompiledSqlScenario,
    CompilePipelineResult,
    ScenarioExecutionPlan,
    SqlLexicalSyntax,
)
from sqlbuild.executor.pipeline._helpers import scenario as scenario_pipeline
from sqlbuild.executor.scenario.models import (
    ScenarioLocalReplaySource,
    ScenarioRunOptions,
    ScenarioRunResult,
    ScenarioTestSettings,
)
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.observability import EventDispatcher, LifecycleEvent, dispatcher_scope
from tests.unit.src.sqlbuild.executor.pipeline._helpers._test_types import (
    ScenarioConnectionLifecycleTestCase,
    ScenarioFailureHelpTestCase,
    ScenarioPlanningLifecycleTestCase,
    ScenarioTestPipelineTestCase,
)
from tests.unit.src.sqlbuild.executor.pipeline._helpers.helpers import (
    ScenarioLocalPipelineTestAdapter,
    ScenarioPipelinePlanBuilder,
    ScenarioPipelineTestAdapter,
    build_scenario_pipeline_result,
    describe_lifecycle_events,
)


@pytest.mark.parametrize(
    "test_case",
    [
        ScenarioTestPipelineTestCase(
            description="continues after one scenario planning failure",
            scenario_names=("passing_scenario", "planning_failure"),
            planning_failure_name="planning_failure",
            expected_statuses=("success", "failed"),
            expected_started_names=("passing_scenario", "planning_failure"),
            expected_completed_names=("passing_scenario", "planning_failure"),
            expected_completed_plan_names=("passing_scenario", None),
            expected_connection_events=("connect:pipeline.duckdb", "close"),
            expected_error_fragment="scenario planning failed",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_selected_scenarios_when_running_scenario_test_pipeline_then_orchestrates_batch(
    monkeypatch: pytest.MonkeyPatch,
    test_case: ScenarioTestPipelineTestCase,
) -> None:
    pipeline_result: CompilePipelineResult = build_scenario_pipeline_result(
        scenario_names=test_case.scenario_names,
    )
    adapter: ScenarioPipelineTestAdapter = ScenarioPipelineTestAdapter()
    lifecycle_events: list[LifecycleEvent] = []
    dispatcher: EventDispatcher = EventDispatcher()
    dispatcher.subscribe_lifecycle(subscriber=lifecycle_events.append, accepts_opaque=False)
    started_names: list[str] = []
    completed_names: list[str] = []
    completed_plan_names: list[str | None] = []

    def execute_run(
        *,
        scenario_plan: ScenarioExecutionPlan,
        adapter: ScenarioPipelineTestAdapter,
        connection: Any,
        run_id: str,
        retain: bool,
        options: ScenarioRunOptions,
    ) -> ScenarioRunResult:
        del adapter, connection, run_id, retain, options
        return ScenarioRunResult(
            scenario_name=scenario_plan.name,
            status=ExecutionStatus.SUCCESS,
        )

    def complete_scenario(
        scenario: CompiledSqlScenario,
        scenario_plan: ScenarioExecutionPlan | None,
        _result: ScenarioRunResult,
    ) -> None:
        completed_names.append(scenario.name)
        completed_plan_names.append(getattr(scenario_plan, "name", None))

    monkeypatch.setattr(
        scenario_pipeline,
        "build_scenario_plan",
        ScenarioPipelinePlanBuilder(
            planning_failure_name=test_case.planning_failure_name,
            error_message=test_case.expected_error_fragment,
        ),
    )
    monkeypatch.setattr(scenario_pipeline, "execute_scenario_run", execute_run)

    with dispatcher_scope(dispatcher):
        results: tuple[ScenarioRunResult, ...] = scenario_pipeline.run_scenario_test_pipeline(
            pipeline_result=pipeline_result,
            scenarios=pipeline_result.project.sql_scenarios,
            connection_config={"database": "pipeline.duckdb"},
            adapter=adapter,
            project_name="waffle_shop",
            settings=ScenarioTestSettings(retain=False),
            on_scenario_start=lambda scenario: started_names.append(scenario.name),
            on_scenario_complete=complete_scenario,
        )

    assert tuple(result.status for result in results) == test_case.expected_statuses
    assert tuple(started_names) == test_case.expected_started_names
    assert tuple(completed_names) == test_case.expected_completed_names
    assert tuple(completed_plan_names) == test_case.expected_completed_plan_names
    assert tuple(adapter.events) == test_case.expected_connection_events
    assert results[-1].error_message is not None
    assert test_case.expected_error_fragment in results[-1].error_message
    resource_events: list[LifecycleEvent] = lifecycle_events[2:]
    assert tuple(event.event_type for event in lifecycle_events) == (
        "operation_started",
        "operation_completed",
        "resource_attempt_started",
        "resource_attempt_completed",
        "resource_attempt_started",
        "resource_attempt_failed",
    ), describe_lifecycle_events(lifecycle_events)
    assert tuple(event.resource_id for event in resource_events) == (
        "sql_scenario:passing_scenario",
        "sql_scenario:passing_scenario",
        "sql_scenario:planning_failure",
        "sql_scenario:planning_failure",
    )
    assert tuple(event.run_id for event in resource_events) == ("scenario-test-run",) * 4


@pytest.mark.parametrize(
    "test_case",
    (
        ScenarioConnectionLifecycleTestCase(
            description="warehouse test pipeline observes the target connection",
            expected_event_types=("operation_started", "operation_completed"),
            expected_operation_names=("scenario_target_connection",) * 2,
            expected_connection_events=("connect:pipeline.duckdb", "close"),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_warehouse_test_pipeline_when_connecting_then_publishes_connection_operation(
    test_case: ScenarioConnectionLifecycleTestCase,
) -> None:
    pipeline_result: CompilePipelineResult = build_scenario_pipeline_result(scenario_names=())
    adapter: ScenarioPipelineTestAdapter = ScenarioPipelineTestAdapter()
    lifecycle_events: list[LifecycleEvent] = []
    dispatcher: EventDispatcher = EventDispatcher()
    dispatcher.subscribe_lifecycle(subscriber=lifecycle_events.append, accepts_opaque=False)

    with dispatcher_scope(dispatcher):
        _ = scenario_pipeline.run_scenario_test_pipeline(
            pipeline_result=pipeline_result,
            scenarios=(),
            connection_config={"database": "pipeline.duckdb"},
            adapter=adapter,
            project_name="waffle_shop",
            settings=ScenarioTestSettings(retain=False),
        )

    assert tuple(event.event_type for event in lifecycle_events) == test_case.expected_event_types
    assert (
        tuple(event.payload.get("operation_name") for event in lifecycle_events)
        == test_case.expected_operation_names
    )
    assert tuple(adapter.events) == test_case.expected_connection_events


@pytest.mark.parametrize(
    "test_case",
    (
        ScenarioPlanningLifecycleTestCase(
            description="local planning failure has one failed scenario attempt",
            expected_resource_id="sql_scenario:local_planning_failure",
            expected_run_id="scenario-test-run",
            expected_terminal="resource_attempt_failed",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_local_scenario_planning_failure_when_running_then_canonical_attempt_fails(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    test_case: ScenarioPlanningLifecycleTestCase,
) -> None:
    pipeline_result: CompilePipelineResult = build_scenario_pipeline_result(
        scenario_names=("local_planning_failure",)
    )
    monkeypatch.setattr(
        scenario_pipeline,
        "build_scenario_plan",
        ScenarioPipelinePlanBuilder(
            planning_failure_name="local_planning_failure",
            error_message="local scenario planning failed",
        ),
    )
    lifecycle_events: list[LifecycleEvent] = []
    dispatcher: EventDispatcher = EventDispatcher()
    dispatcher.subscribe_lifecycle(subscriber=lifecycle_events.append, accepts_opaque=False)

    with dispatcher_scope(dispatcher):
        results: tuple[ScenarioRunResult, ...] = scenario_pipeline.run_scenario_local_test_pipeline(
            project_dir=tmp_path,
            pipeline_result=pipeline_result,
            scenarios=pipeline_result.project.sql_scenarios,
            adapter=ScenarioLocalPipelineTestAdapter(),
            project_name="waffle_shop",
            replay_source=ScenarioLocalReplaySource(lexical_syntax=SqlLexicalSyntax()),
            local_test_allow={},
        )

    assert results[0].status == ExecutionStatus.FAILED
    assert tuple(event.resource_id for event in lifecycle_events) == (
        test_case.expected_resource_id,
        test_case.expected_resource_id,
    )
    assert tuple(event.run_id for event in lifecycle_events) == (
        test_case.expected_run_id,
        test_case.expected_run_id,
    )
    assert lifecycle_events[-1].event_type == test_case.expected_terminal


class _CodedScenarioError(Exception):
    def __init__(self, *, code: str, message: str, help: str | None = None) -> None:
        super().__init__(message)
        self.code = code
        self.message = message
        self.help = help


@pytest.mark.parametrize(
    "test_case",
    (
        ScenarioFailureHelpTestCase(
            description="coded user error keeps no bug help when help is absent",
            error=_CodedScenarioError(code="S504", message="boom"),
            expected_help=None,
        ),
        ScenarioFailureHelpTestCase(
            description="coded user error preserves explicit help",
            error=_CodedScenarioError(code="S504", message="boom", help="Rename the source."),
            expected_help="Rename the source.",
        ),
        ScenarioFailureHelpTestCase(
            description="uncoded error keeps the internal bug help",
            error=RuntimeError("boom"),
            expected_help=(
                "This is likely a SQLBuild bug. Please file an issue with the scenario name."
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_scenario_exception_when_resolving_help_then_avoids_bug_help_for_user_errors(
    test_case: ScenarioFailureHelpTestCase,
) -> None:
    assert scenario_pipeline._scenario_failure_help(test_case.error) == test_case.expected_help
