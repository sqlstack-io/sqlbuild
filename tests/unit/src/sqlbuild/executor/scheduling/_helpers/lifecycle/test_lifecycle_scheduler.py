"""Tests for the generic lifecycle scheduler."""

from __future__ import annotations

import pytest

from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.scheduling.main._run_lifecycle import run_lifecycle_scheduler
from sqlbuild.executor.scheduling.models import (
    LifecycleExecutionNode,
    LifecycleSchedulerResult,
)
from sqlbuild.executor.scheduling.types import LifecycleNodeStatus
from tests.unit.src.sqlbuild.executor.scheduling._helpers.lifecycle._test_types import (
    LifecycleSchedulerErrorTestCase,
    LifecycleSchedulerTestCase,
)
from tests.unit.src.sqlbuild.executor.scheduling._helpers.lifecycle.helpers import (
    lifecycle_success,
    record_lifecycle_success,
)


@pytest.mark.parametrize(
    "test_case",
    [
        LifecycleSchedulerTestCase(
            description="runs mixed nodes in topological order",
            expected_order=("load_pages", "summarize_pages", "load_orders"),
            expected_statuses=(
                LifecycleNodeStatus.SUCCESS,
                LifecycleNodeStatus.SUCCESS,
                LifecycleNodeStatus.SUCCESS,
            ),
            expected_skip_reasons=(None, None, None),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_mixed_lifecycle_nodes_when_running_scheduler_then_runs_in_topological_order(
    test_case: LifecycleSchedulerTestCase,
) -> None:
    calls: list[str] = []
    nodes: tuple[LifecycleExecutionNode, ...] = (
        LifecycleExecutionNode(
            name="load_orders", kind="loader", upstream_names=("summarize_pages",)
        ),
        LifecycleExecutionNode(name="load_pages", kind="loader"),
        LifecycleExecutionNode(
            name="summarize_pages", kind="asset", upstream_names=("load_pages",)
        ),
    )

    result: LifecycleSchedulerResult = run_lifecycle_scheduler(
        nodes=nodes,
        skip=lambda node: None,
        handler=lambda node: record_lifecycle_success(node=node, calls=calls),
    )

    assert calls == list(test_case.expected_order)
    assert tuple(node_result.name for node_result in result.results) == test_case.expected_order
    assert (
        tuple(node_result.status for node_result in result.results) == test_case.expected_statuses
    )
    assert tuple(node_result.skip_reason for node_result in result.results) == (
        test_case.expected_skip_reasons
    )


@pytest.mark.parametrize(
    "test_case",
    [
        LifecycleSchedulerErrorTestCase(
            description="raises for unknown dependency",
            expected_error_fragment="depends on unknown node 'missing'",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_unknown_dependency_when_running_scheduler_then_raises_input_error(
    test_case: LifecycleSchedulerErrorTestCase,
) -> None:
    nodes: tuple[LifecycleExecutionNode, ...] = (
        LifecycleExecutionNode(name="summarize_pages", kind="asset", upstream_names=("missing",)),
    )

    with pytest.raises(ExecutorInputError) as exc_info:
        run_lifecycle_scheduler(nodes=nodes, handler=lifecycle_success, skip=lambda node: None)

    assert test_case.expected_error_fragment in str(exc_info.value)
