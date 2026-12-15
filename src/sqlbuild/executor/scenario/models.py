"""Scenario executor domain models."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from sqlbuild._native import (
    FailureRecord,
    MaterializationType,
    ScenarioArtifactKind,
    ScenarioExecutionPlan,
    ScenarioRelationMap,
    SqlLexicalSyntax,
)
from sqlbuild.adapter.contract.models import LifeCycleEvent
from sqlbuild.adapter.contract.types import TablePromotionMode
from sqlbuild.executor.build.models import FunctionExecutionResult, SeedExecutionResult
from sqlbuild.executor.run.models import ModelExecutionResult
from sqlbuild.executor.scenario.classes.prepared_scenario_schemas import PreparedScenarioSchemas
from sqlbuild.executor.scenario.classes.scenario_interrupts import ScenarioInterrupts
from sqlbuild.executor.scenario.types import ScenarioLocalRunStatus
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.runtime.execution_limits.models import RunItemTimeouts


@dataclass(frozen=True)
class ScenarioFixtureExecutionResult:
    """Outcome of materializing one scenario fixture relation."""

    scenario_name: str
    kind: ScenarioArtifactKind
    logical_name: str
    target_relation: str
    status: ExecutionStatus
    lifecycle_events: tuple[LifeCycleEvent, ...] = field(default_factory=tuple)
    error_code: str | None = None
    error_help: str | None = None
    error_message: str | None = None


@dataclass(frozen=True)
class ScenarioRunOptions:
    """Invocation-wide settings shared by every warehouse scenario run."""

    promotion_mode: TablePromotionMode
    prepared_schemas: PreparedScenarioSchemas | None = None
    interrupts: ScenarioInterrupts = field(default_factory=ScenarioInterrupts)


@dataclass(frozen=True)
class ScenarioCleanupTarget:
    """One planned scenario-owned relation selected for cleanup."""

    kind: ScenarioArtifactKind
    logical_name: str
    target_relation: str
    materialization_type: MaterializationType = MaterializationType.TABLE
    database: str | None = None
    schema: str | None = None
    name: str | None = None
    listed: bool = False


@dataclass(frozen=True)
class ScenarioLocalReplaySource:
    """The project adapter's lexical syntax and the SQL dialect its scenarios are written in."""

    lexical_syntax: SqlLexicalSyntax
    dialect: str | None = None


@dataclass(frozen=True)
class LocalConversion:
    """Declared column types, time zone and source files that SQLBabel reads for local SQL."""

    model_columns: Mapping[str, tuple[tuple[str, str], ...]] = field(default_factory=dict)
    relation_columns: Mapping[tuple[ScenarioArtifactKind, str], Mapping[str, str]] = field(
        default_factory=dict
    )
    time_zone: str | None = None
    model_files: Mapping[str, tuple[str, str]] = field(default_factory=dict)
    scenario_files: Mapping[str, tuple[str, str]] = field(default_factory=dict)
    seed_files: Mapping[str, str] = field(default_factory=dict)
    """Each seed's CSV file as the project spells it, such as `sql/seeds/currencies.csv`."""


@dataclass(frozen=True)
class ScenarioTestSettings:
    """Cleanup, concurrency and time-limit settings for one warehouse scenario test run."""

    retain: bool
    concurrency: int = 1
    timeouts: RunItemTimeouts | None = None


@dataclass(frozen=True)
class ScenarioFailureDetails:
    """Error code, help text, and message for one failed scenario step."""

    error_code: str | None = None
    error_help: str | None = None
    error_message: str | None = None


@dataclass(frozen=True)
class ScenarioStepResults:
    """Per-phase execution results collected during one scenario run."""

    fixture_results: tuple[ScenarioFixtureExecutionResult, ...] = ()
    seed_results: tuple[SeedExecutionResult, ...] = ()
    model_results: tuple[ModelExecutionResult, ...] = ()
    expected_results: tuple[ScenarioExpectedExpectationExecutionResult, ...] = ()
    assertion_results: tuple[ScenarioAssertionExpectationExecutionResult, ...] = ()


@dataclass(frozen=True)
class ScenarioCleanupExecutionResult:
    """Outcome of dropping planned scenario-owned relations."""

    scenario_name: str
    status: ExecutionStatus
    targets: tuple[ScenarioCleanupTarget, ...] = field(default_factory=tuple)
    lifecycle_events: tuple[LifeCycleEvent, ...] = field(default_factory=tuple)
    error_code: str | None = None
    error_help: str | None = None
    error_message: str | None = None


@dataclass(frozen=True)
class ScenarioExpectedExpectationExecutionResult:
    """Outcome of comparing one scenario model relation to expected SQL; no counts if not run."""

    scenario_name: str
    model_name: str
    status: ExecutionStatus
    actual_row_count: int | None = None
    expected_row_count: int | None = None
    mismatched_row_count: int | None = None
    missing_row_count: int | None = None
    error_code: str | None = None
    error_help: str | None = None
    error_message: str | None = None


@dataclass(frozen=True)
class ScenarioAssertionExpectationExecutionResult:
    """Outcome of executing one zero-row scenario assertion; no count if it did not run."""

    scenario_name: str
    name: str
    status: ExecutionStatus
    failing_row_count: int | None = None
    sample_rows: tuple[tuple[object, ...], ...] = field(default_factory=tuple)
    error_code: str | None = None
    error_help: str | None = None
    error_message: str | None = None


@dataclass(frozen=True)
class ScenarioRunResult:
    """Result for one scenario execution run."""

    scenario_name: str
    status: ExecutionStatus
    retained: bool = False
    local_status: ScenarioLocalRunStatus | None = None
    local_duckdb_path: Path | None = None
    local_execution_plan: ScenarioExecutionPlan | None = None
    relation_map: ScenarioRelationMap | None = None
    fixture_results: tuple[ScenarioFixtureExecutionResult, ...] = field(default_factory=tuple)
    seed_results: tuple[SeedExecutionResult, ...] = field(default_factory=tuple)
    function_results: tuple[FunctionExecutionResult, ...] = field(default_factory=tuple)
    model_results: tuple[ModelExecutionResult, ...] = field(default_factory=tuple)
    expected_results: tuple[ScenarioExpectedExpectationExecutionResult, ...] = field(
        default_factory=tuple
    )
    assertion_results: tuple[ScenarioAssertionExpectationExecutionResult, ...] = field(
        default_factory=tuple
    )
    prepare_cleanup_result: ScenarioCleanupExecutionResult | None = None
    cleanup_result: ScenarioCleanupExecutionResult | None = None
    error_code: str | None = None
    error_help: str | None = None
    error_message: str | None = None
    duration_ms: float | None = None
    local_refusal: dict[str, str] | None = None
    failure: FailureRecord | None = field(default=None, compare=False, repr=False)


@dataclass(frozen=True)
class LocalSql:
    """SQL a local scenario run executes, and the DuckDB macros it calls."""

    sql: str
    macros: tuple[str, ...] = ()
    python_functions: tuple[Mapping[str, Any], ...] = ()
