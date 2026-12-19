from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

from sqlbuild._native import ScenarioExecutionPlan
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.executor.scenario.classes.scenario_interrupts import ScenarioInterrupts
from sqlbuild.executor.scheduling.types import ExecutionStatus


@dataclass(frozen=True)
class ScenarioFixtureMaterializationIntegrationTestCase:
    description: str
    expected_statuses: tuple[ExecutionStatus, ...]
    expected_rows_by_relation: dict[str, tuple[tuple[object, ...], ...]]


@dataclass(frozen=True)
class ScenarioCleanupIntegrationTestCase:
    description: str
    expected_status: ExecutionStatus
    planned_relation_names: tuple[str, ...]
    retained_relation_name: str


@dataclass(frozen=True)
class ScenarioFixtureFailureIntegrationTestCase:
    description: str
    expected_status: ExecutionStatus
    expected_error_fragment: str
    expected_log_fragment: str


@dataclass(frozen=True)
class ScenarioProjectSeedLoadIntegrationTestCase:
    description: str
    expected_statuses: tuple[ExecutionStatus, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ScenarioModelBuildIntegrationTestCase:
    description: str
    expected_statuses: tuple[ExecutionStatus, ...]
    expected_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ScenarioExpectedExpectationIntegrationTestCase:
    description: str
    expected_sql: str
    expected_status: ExecutionStatus
    expected_actual_row_count: int
    expected_expected_row_count: int
    expected_mismatched_row_count: int


@dataclass(frozen=True)
class ScenarioAssertionExpectationIntegrationTestCase:
    description: str
    assertion_sql: str
    expected_status: ExecutionStatus
    expected_failing_row_count: int
    expected_sample_rows: tuple[tuple[object, ...], ...]


@dataclass(frozen=True)
class ScenarioInterruptCleanupIntegrationTestCase:
    description: str
    cancel: Callable[[DuckDbAdapter, Any, ScenarioExecutionPlan], None]
    stop: Callable[[ScenarioInterrupts], None]
    expected_status: ExecutionStatus
    expected_left_behind: bool
