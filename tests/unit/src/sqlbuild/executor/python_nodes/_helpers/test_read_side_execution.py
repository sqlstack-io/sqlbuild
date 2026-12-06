"""Tests for Python read-side SQL-read Python execution tracking."""

from __future__ import annotations

import pytest

from sqlbuild._native import BuildVerdicts, PythonNodeGraph
from sqlbuild.compiler.python_nodes.types import PythonNodeStatus
from sqlbuild.executor.python_nodes.classes.read_side_python_execution_tracker import (
    ReadSidePythonExecutionTracker,
)
from sqlbuild.executor.python_nodes.models import PythonNodeRuntime
from tests.unit.src.sqlbuild.executor.python_nodes._helpers._test_types import (
    ReadSidePythonTrackerTestCase,
)
from tests.unit.src.sqlbuild.executor.python_nodes._helpers.helpers import (
    PythonNodeContextTestAdapter,
    build_read_side_sql_task_asset_graph,
    read_side_calls,
    reset_read_side_calls,
)


@pytest.mark.parametrize(
    "test_case",
    [
        ReadSidePythonTrackerTestCase(
            description="runs Python on a SQL dependency this build does not run without waiting",
            selected_names=frozenset({"profile_stg_orders", "export_stg_profile"}),
            expected_result_names=("profile_stg_orders", "export_stg_profile"),
            expected_call_order=("profile_stg_orders", "export_stg_profile"),
            expected_statuses=(PythonNodeStatus.SUCCESS, PythonNodeStatus.SUCCESS),
            expected_skip_reasons=(None, None),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sql_deps_outside_the_build_when_tracking_read_side_then_runs_ready_python_nodes(
    test_case: ReadSidePythonTrackerTestCase,
) -> None:
    graph: PythonNodeGraph = build_read_side_sql_task_asset_graph()
    reset_read_side_calls()
    tracker: ReadSidePythonExecutionTracker = ReadSidePythonExecutionTracker(
        python_graph=graph,
        verdicts=BuildVerdicts.for_python(graph),
        selected_python_names=test_case.selected_names,
        runtime=PythonNodeRuntime(
            adapter=PythonNodeContextTestAdapter(),
            connection_config={},
            connection=object(),
            run_id="test_run",
            target="dev",
            vars={},
            is_reload=False,
            default_schema="default_schema",
        ),
    )

    tracker.dispatch_ready_python_nodes()

    assert tuple(result.node_name for result in tracker.results) == test_case.expected_result_names
    assert tuple(result.status for result in tracker.results) == test_case.expected_statuses
    assert (
        tuple(result.skip_reason for result in tracker.results) == test_case.expected_skip_reasons
    )
    assert read_side_calls() == test_case.expected_call_order
