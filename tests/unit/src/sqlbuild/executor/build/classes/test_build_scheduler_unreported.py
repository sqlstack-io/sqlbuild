"""An error that escapes a node's boundary to the scheduler stops the build: a failure of the
scheduler's own work around the node fails that node and says so, and an interrupt or the build's
time limit fails nothing."""

from __future__ import annotations

import pytest

from sqlbuild._native import CompiledResourceType
from sqlbuild.executor.build.exceptions import BuildSchedulerError
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.runtime.execution_limits.exceptions import ExecutionDurationLimitError
from tests.unit.src.sqlbuild.executor.build.classes._test_types import (
    MidFlightRecordingFailureTestCase,
    UnreportedNodeTestCase,
)
from tests.unit.src.sqlbuild.executor.build.classes.helpers import (
    run_build_whose_node_raises,
    run_build_whose_recording_fails_mid_flight,
)


@pytest.mark.parametrize(
    "test_case",
    [
        UnreportedNodeTestCase(
            description="the scheduler's own work failing around a node fails it and stops the build",
            error=ConnectionResetError("warehouse connection reset"),
            expected_recorded=[
                (
                    "orders",
                    ExecutionStatus.FAILED,
                    "the build scheduler failed while running model:orders: "
                    "warehouse connection reset",
                    None,
                )
            ],
            expected_escaped=BuildSchedulerError,
        ),
        UnreportedNodeTestCase(
            description="when recording the failure raises, the scheduler's error still escapes",
            error=ConnectionResetError("warehouse connection reset"),
            recording_error=RuntimeError("heartbeat lost"),
            expected_recorded=[
                (
                    "orders",
                    ExecutionStatus.FAILED,
                    "the build scheduler failed while running model:orders: "
                    "warehouse connection reset",
                    None,
                )
            ],
            expected_escaped=BuildSchedulerError,
        ),
        UnreportedNodeTestCase(
            description="a load whose scheduler work failed before it counted rows has no count",
            error=ConnectionResetError("warehouse connection reset"),
            resource_type=CompiledResourceType.LOAD,
            expected_recorded=[
                (
                    "orders",
                    ExecutionStatus.FAILED,
                    "the build scheduler failed while running load:orders: "
                    "warehouse connection reset",
                    None,
                )
            ],
            expected_escaped=BuildSchedulerError,
        ),
        UnreportedNodeTestCase(
            description="a source whose scheduler work failed before it counted rows has no count",
            error=ConnectionResetError("warehouse connection reset"),
            resource_type=CompiledResourceType.SOURCE,
            expected_recorded=[
                (
                    "orders",
                    ExecutionStatus.FAILED,
                    "the build scheduler failed while running source:orders: "
                    "warehouse connection reset",
                    None,
                )
            ],
            expected_escaped=BuildSchedulerError,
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
def test_given_an_error_escaping_a_node_when_the_build_runs_then_the_build_stops(
    test_case: UnreportedNodeTestCase,
) -> None:
    escaped, recorded = run_build_whose_node_raises(
        test_case.error,
        recording_error=test_case.recording_error,
        resource_type=test_case.resource_type,
    )

    assert escaped is (test_case.expected_escaped or type(test_case.error))
    assert recorded == test_case.expected_recorded


@pytest.mark.parametrize(
    "test_case",
    [
        MidFlightRecordingFailureTestCase(
            description="the running node is drained and recorded before the scheduler error escapes",
            expected_message=(
                "the build scheduler failed while recording model:orders's result: "
                "RuntimeError: heartbeat lost"
            ),
            expected_recorded=[("customers", ExecutionStatus.SUCCESS)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_recording_a_result_failing_while_a_node_runs_when_building_then_the_build_stops(
    test_case: MidFlightRecordingFailureTestCase,
) -> None:
    escaped, recorded, in_flight = run_build_whose_recording_fails_mid_flight()

    assert isinstance(escaped, BuildSchedulerError)
    assert str(escaped) == test_case.expected_message
    assert recorded == test_case.expected_recorded
    assert in_flight == set()
