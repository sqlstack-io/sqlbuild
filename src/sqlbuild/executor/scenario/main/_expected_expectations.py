"""Scenario expected-output expectation execution."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import ScenarioExpectedExpectationPlan, build_scenario_expected_comparison_sql
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.adapter.relations.main.resolve_relation_location_qualified_name import (
    resolve_relation_location_qualified_name,
)
from sqlbuild.adapter.relations.types import RelationLocation
from sqlbuild.executor.run.constants import CLOSING_SEMICOLON
from sqlbuild.executor.scenario._helpers.lifecycle.variant_comparison import (
    variant_compared_columns,
)
from sqlbuild.executor.scenario.constants import (
    SCENARIO_EXEC_EXPECTED_ERRORED,
    SCENARIO_EXEC_EXPECTED_FAILED,
    SCENARIO_EXEC_EXPECTED_INTERNAL,
)
from sqlbuild.executor.scenario.models import ScenarioExpectedExpectationExecutionResult
from sqlbuild.executor.scheduling.types import ExecutionStatus


def execute_scenario_expected_expectation(
    *,
    scenario_name: str,
    expectation: ScenarioExpectedExpectationPlan,
    adapter: BaseAdapter,
    connection: Any,
) -> ScenarioExpectedExpectationExecutionResult:
    """Compare one scenario-built model relation with its expected query."""

    actual_relation: str = resolve_relation_location_qualified_name(
        adapter=adapter, location=expectation.actual_destination
    )
    try:
        compared_names: tuple[str, ...] | None = (
            expectation.compared_columns
            or _shared_column_names(adapter=adapter, connection=connection, expectation=expectation)
        )
        comparison_sql: str = build_scenario_expected_comparison_sql(
            actual_sql=f"SELECT * FROM {actual_relation}",
            expected_sql=expectation.expected_sql,
            set_difference_operator=adapter.render_set_difference_operator(),
            compared_columns=variant_compared_columns(
                adapter=adapter,
                connection=connection,
                location=expectation.actual_destination,
                compared_columns=compared_names,
            ),
            compared_names=compared_names,
            sql_analysis_dialect=adapter.sql_analysis_dialect(),
        )
        cursor: Any = adapter.execute(connection=connection, sql=comparison_sql)
        row: Any | None = cursor.fetchone()
    except Exception as exc:
        error_message: str = (
            f"scenario '{scenario_name}' expected comparison for model "
            f"'{expectation.model_name}' encountered an execution error: {exc}"
        )
        return ScenarioExpectedExpectationExecutionResult(
            scenario_name=scenario_name,
            model_name=expectation.model_name,
            status=ExecutionStatus.FAILED,
            error_code=SCENARIO_EXEC_EXPECTED_ERRORED,
            error_help="Inspect the expected CTE SQL and rerun with --retain to inspect relations.",
            error_message=error_message,
        )

    if row is None:
        return ScenarioExpectedExpectationExecutionResult(
            scenario_name=scenario_name,
            model_name=expectation.model_name,
            status=ExecutionStatus.FAILED,
            error_code=SCENARIO_EXEC_EXPECTED_INTERNAL,
            error_help=(
                "This is likely a SQLBuild bug. Please file an issue with the scenario name."
            ),
            error_message=(
                f"scenario '{scenario_name}' expected comparison for model "
                f"'{expectation.model_name}' returned no comparison row"
            ),
        )

    actual_count: int = int(row[0])
    expected_count: int = int(row[1])
    mismatched_count: int = int(row[2])
    missing_count: int = int(row[3])
    status: ExecutionStatus = (
        ExecutionStatus.SUCCESS
        if mismatched_count == 0 and missing_count == 0 and actual_count == expected_count
        else ExecutionStatus.FAILED
    )
    error_message = None
    if status == ExecutionStatus.FAILED:
        error_message = (
            f"scenario '{scenario_name}' expected comparison for model "
            f"'{expectation.model_name}' failed: "
            f"actual={actual_count} expected={expected_count} mismatched={mismatched_count} "
            f"missing={missing_count}"
        )
    return ScenarioExpectedExpectationExecutionResult(
        scenario_name=scenario_name,
        model_name=expectation.model_name,
        status=status,
        actual_row_count=actual_count,
        expected_row_count=expected_count,
        mismatched_row_count=mismatched_count,
        missing_row_count=missing_count,
        error_code=SCENARIO_EXEC_EXPECTED_FAILED if status == ExecutionStatus.FAILED else None,
        error_help=(
            "Compare the expected CTE with the retained scenario model relation. "
            "Rerun with --retain to inspect scenario-owned artifacts."
            if status == ExecutionStatus.FAILED
            else None
        ),
        error_message=error_message,
    )


def _shared_column_names(
    *, adapter: BaseAdapter, connection: Any, expectation: ScenarioExpectedExpectationPlan
) -> tuple[str, ...] | None:
    """The built relation's columns when the expected query has the same names, else None."""

    location: RelationLocation = expectation.actual_destination
    actual: tuple[str, ...] = tuple(
        column.name
        for column in adapter.get_columns(
            connection=connection,
            database=location.database,
            schema=location.schema,
            name=location.name,
        )
    )
    expected: tuple[str, ...] = adapter.query_column_names(
        connection=connection,
        sql=f"\n{CLOSING_SEMICOLON.sub('', expectation.expected_sql.strip())}\n",
    )
    if sorted(map(column_name_key, actual)) != sorted(map(column_name_key, expected)):
        return None
    return tuple(adapter.render_exact_identifier(name) for name in actual)
