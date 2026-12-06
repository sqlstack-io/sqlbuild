"""A node whose execution raises before it reports a result fails, unless the build itself stopped."""

from __future__ import annotations

import pytest

from sqlbuild._native import CompiledResourceType
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.runtime.execution_limits.exceptions import ExecutionDurationLimitError
from tests.unit.src.sqlbuild.executor.build.classes._test_types import UnreportedNodeTestCase
from tests.unit.src.sqlbuild.executor.build.classes.helpers import run_build_whose_node_raises


@pytest.mark.parametrize(
    "test_case",
    [
        UnreportedNodeTestCase(
            description="an error escaping the node fails it with that error and still escapes",
            error=ConnectionResetError("warehouse connection reset"),
            expected_recorded=[
                (
                    "orders",
                    ExecutionStatus.FAILED,
                    "execution ended before the node reported a result: warehouse connection reset",
                    None,
                )
            ],
        ),
        UnreportedNodeTestCase(
            description="when recording the failure raises, the node's own error still escapes",
            error=ConnectionResetError("warehouse connection reset"),
            recording_error=RuntimeError("heartbeat lost"),
            expected_recorded=[
                (
                    "orders",
                    ExecutionStatus.FAILED,
                    "execution ended before the node reported a result: warehouse connection reset",
                    None,
                )
            ],
        ),
        UnreportedNodeTestCase(
            description="a load that raised before it counted its rows fails with no row count",
            error=ConnectionResetError("warehouse connection reset"),
            resource_type=CompiledResourceType.LOAD,
            expected_recorded=[
                (
                    "orders",
                    ExecutionStatus.FAILED,
                    "execution ended before the node reported a result: warehouse connection reset",
                    None,
                )
            ],
        ),
        UnreportedNodeTestCase(
            description="a source that raised before it counted its rows fails with no row count",
            error=ConnectionResetError("warehouse connection reset"),
            resource_type=CompiledResourceType.SOURCE,
            expected_recorded=[
                (
                    "orders",
                    ExecutionStatus.FAILED,
                    "execution ended before the node reported a result: warehouse connection reset",
                    None,
                )
            ],
        ),
        UnreportedNodeTestCase(
            description="a run cancel stops the build without failing the running node",
            error=KeyboardInterrupt("run cancellation requested"),
            expected_recorded=[],
        ),
        UnreportedNodeTestCase(
            description="the build's own time limit stops it without failing the running node",
            error=ExecutionDurationLimitError(
                target_name=None, max_duration="1m", remediation=None
            ),
            expected_recorded=[],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_node_that_raises_when_the_build_runs_then_only_a_node_error_fails_it(
    test_case: UnreportedNodeTestCase,
) -> None:
    escaped, recorded = run_build_whose_node_raises(
        test_case.error,
        recording_error=test_case.recording_error,
        resource_type=test_case.resource_type,
    )

    assert escaped is type(test_case.error)
    assert recorded == test_case.expected_recorded
