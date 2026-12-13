"""Cleanup a first Ctrl+C starts survives that press's late cancel; termination still stops it."""

from __future__ import annotations

from typing import Any

import pytest

from sqlbuild._native import ScenarioExecutionPlan
from sqlbuild.executor.scenario._helpers.lifecycle.fixtures import execute_scenario_fixtures
from sqlbuild.executor.scenario.classes.scenario_interrupts import ScenarioInterrupts
from sqlbuild.executor.scenario.main._cleanup import execute_scenario_cleanup
from sqlbuild.executor.scenario.models import ScenarioCleanupExecutionResult
from sqlbuild.executor.scheduling.types import ExecutionStatus
from tests.integration.src.sqlbuild.executor.scenario._test_types import (
    ScenarioInterruptCleanupIntegrationTestCase,
)
from tests.integration.src.sqlbuild.executor.scenario.helpers import (
    SCENARIO_NAME,
    CancelDuringFirstDrop,
    build_duckdb_cleanup_plan,
    cancel_at_first_press,
    cancel_at_termination,
    create_table,
    interrupt_at_repeat_press,
    leave_running,
    relation_exists,
)

_PLANNED_RELATIONS: tuple[str, ...] = (
    "__sqb_51b385aebe20__source__raw__orders",
    "__sqb_51b385aebe20__ref__stg_customers",
    "__sqb_51b385aebe20__seed__country_codes",
    "__sqb_51b385aebe20__model__daily_revenue",
)


@pytest.mark.parametrize(
    "test_case",
    [
        ScenarioInterruptCleanupIntegrationTestCase(
            description="the first press's late cancel lets every later drop finish",
            cancel=cancel_at_first_press,
            stop=ScenarioInterrupts.request_stop,
            expected_status=ExecutionStatus.SUCCESS,
            expected_left_behind=False,
        ),
        ScenarioInterruptCleanupIntegrationTestCase(
            description="cleanup no stop request started is still cancelled by a first press",
            cancel=cancel_at_first_press,
            stop=leave_running,
            expected_status=ExecutionStatus.FAILED,
            expected_left_behind=True,
        ),
        ScenarioInterruptCleanupIntegrationTestCase(
            description="a termination's cancel still stops cleanup",
            cancel=cancel_at_termination,
            stop=ScenarioInterrupts.request_stop,
            expected_status=ExecutionStatus.FAILED,
            expected_left_behind=True,
        ),
        ScenarioInterruptCleanupIntegrationTestCase(
            description="a repeat press still interrupts the cleanup connection",
            cancel=interrupt_at_repeat_press,
            stop=ScenarioInterrupts.request_stop,
            expected_status=ExecutionStatus.FAILED,
            expected_left_behind=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_interrupted_scenario_when_a_cancel_lands_during_cleanup_then_onlycancel_at_termination_or_repeat_stops_it(
    test_case: ScenarioInterruptCleanupIntegrationTestCase,
) -> None:
    adapter: CancelDuringFirstDrop = CancelDuringFirstDrop()
    connection: Any = adapter.connect({"database": ":memory:"})
    scenario_plan: ScenarioExecutionPlan = build_duckdb_cleanup_plan()
    execute_scenario_fixtures(
        scenario_name=SCENARIO_NAME,
        fixture_plans=scenario_plan.fixture_plans,
        adapter=adapter,
        connection=connection,
    )
    create_table(connection, "__sqb_51b385aebe20__model__daily_revenue")
    interrupts: ScenarioInterrupts = ScenarioInterrupts()
    test_case.stop(interrupts)
    adapter.before_first["DROP"] = lambda: test_case.cancel(adapter, connection, scenario_plan)

    try:
        with interrupts.cleanup_statements():
            result: ScenarioCleanupExecutionResult = execute_scenario_cleanup(
                scenario_plan=scenario_plan, adapter=adapter, connection=connection
            )
        left_behind: bool = any(relation_exists(connection, name) for name in _PLANNED_RELATIONS)
    finally:
        adapter.close(connection)

    assert (result.status, left_behind, adapter.before_first) == (
        test_case.expected_status,
        test_case.expected_left_behind,
        {},
    )
