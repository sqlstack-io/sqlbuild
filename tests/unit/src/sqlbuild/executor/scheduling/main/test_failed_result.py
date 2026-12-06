"""A failed node result is built only with a reason, which fills the result's message fields."""

from __future__ import annotations

from typing import Any

import pytest

from sqlbuild._native import FailureRecordError
from sqlbuild.executor.clone.models import CloneItemResult
from sqlbuild.executor.clone.types import CloneAction, CloneStatus
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.run.models import ModelExecutionResult
from sqlbuild.executor.run.types import ExecutionPhase
from sqlbuild.executor.scheduling.exceptions import FailedResultError
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.types import ExecutionStatus
from tests.unit.src.sqlbuild.executor.scheduling.main._test_types import (
    FailedResultTestCase,
    RefusedFailedResultTestCase,
)
from tests.unit.src.sqlbuild.executor.scheduling.main.helpers import MessageNoneError, raised

_THIS_TEST: str = (
    "tests.unit.src.sqlbuild.executor.scheduling.main.test_failed_result."
    "test_given_nothing_says_why_when_building_failed_result_then_it_is_refused"
)


@pytest.mark.parametrize(
    "test_case",
    [
        FailedResultTestCase(
            description="a model's reason, code and phase fill its own fields",
            target=ModelExecutionResult,
            arguments={
                "reason": "Staging failed",
                "error": RuntimeError("relation missing"),
                "phase": ExecutionPhase.STAGING,
                "code": "E101",
                "model_name": "fct_orders",
                "status": ExecutionStatus.FAILED,
            },
            expected_fields={
                "error_message": "Staging failed: relation missing",
                "error_code": "E101",
                "failed_phase": ExecutionPhase.STAGING,
            },
            expected_record={
                "node": "model:fct_orders",
                "reason": "Staging failed: relation missing",
                "phase": "staging",
                "error_type": "RuntimeError",
            },
        ),
        FailedResultTestCase(
            description="a loader without a code field keeps the code only on its record",
            target=LoadExecutionResult,
            arguments={
                "error": raised(TimeoutError()),
                "phase": "read",
                "code": "E200",
                "source_name": "events",
                "loader_name": "raw_events",
                "status": ExecutionStatus.FAILED,
                "target": "raw.events",
                "rows_affected": None,
            },
            expected_fields={
                "error_message": (
                    'TimeoutError raised without a message (File "helpers.py", line 10, in raised)'
                ),
                "rows_affected": None,
            },
            expected_record={
                "node": "source:events",
                "phase": "read",
                "code": "E200",
                "error_type": "TimeoutError",
            },
        ),
        FailedResultTestCase(
            description="an exception whose message attribute is None is worded by its text",
            target=ModelExecutionResult,
            arguments={
                "error": MessageNoneError("relation orders is locked"),
                "code": "N001",
                "model_name": "fct_orders",
                "status": ExecutionStatus.FAILED,
            },
            expected_fields={"error_message": "relation orders is locked"},
            expected_record={"node": "model:fct_orders", "error_type": "MessageNoneError"},
        ),
        FailedResultTestCase(
            description="a clone item's reason fills its message",
            target=CloneItemResult,
            arguments={
                "reason": "Clone failed",
                "code": "N008",
                "name": "dim_customers",
                "action": CloneAction.CLONED,
                "status": CloneStatus.FAILED,
            },
            expected_fields={"message": "Clone failed", "action": CloneAction.FAILED},
            expected_record={"node": "clone:dim_customers", "reason": "Clone failed"},
        ),
        FailedResultTestCase(
            description="an existing result copied as failed keeps its other fields",
            target=ModelExecutionResult(
                model_name="fct_orders", status=ExecutionStatus.SUCCESS, rows_affected=7
            ),
            arguments={
                "reason": "Timed out after 30s",
                "code": "T001",
                "status": ExecutionStatus.FAILED,
            },
            expected_fields={
                "status": ExecutionStatus.FAILED,
                "rows_affected": 7,
                "error_message": "Timed out after 30s",
                "error_code": "T001",
            },
            expected_record={"node": "model:fct_orders", "reason": "Timed out after 30s"},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_failure_when_building_failed_result_then_result_and_record_say_why(
    test_case: FailedResultTestCase,
) -> None:
    result: Any = failed_result(test_case.target, **test_case.arguments)

    actual_fields: dict[str, Any] = {
        name: getattr(result, name) for name in test_case.expected_fields
    }
    actual_record: dict[str, Any] = {
        name: getattr(result.failure, name) for name in test_case.expected_record
    }
    assert actual_fields == test_case.expected_fields, test_case.description
    assert actual_record == test_case.expected_record, test_case.description
    assert result.failure.code_path.endswith(
        "test_given_failure_when_building_failed_result_then_result_and_record_say_why"
    ), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        RefusedFailedResultTestCase(
            description="no reason and no exception is refused, naming the node and the caller",
            arguments={"reason": "  "},
            expected_error=FailureRecordError,
            expected_message=(
                f"internal error: {_THIS_TEST} recorded model:fct_orders as failed without a reason"
            ),
        ),
        RefusedFailedResultTestCase(
            description="a reason without an error code is refused, naming the node and the caller",
            arguments={"reason": "Staging failed"},
            expected_error=FailureRecordError,
            expected_message=(
                f"internal error: {_THIS_TEST} recorded model:fct_orders as failed without a code"
            ),
        ),
        RefusedFailedResultTestCase(
            description="a message field passed alongside the record is refused",
            arguments={"reason": "Staging failed", "code": "R002", "error_message": ""},
            expected_error=FailedResultError,
            expected_message="failed_result sets error_message from the failure record",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_nothing_says_why_when_building_failed_result_then_it_is_refused(
    test_case: RefusedFailedResultTestCase,
) -> None:
    with pytest.raises(test_case.expected_error) as raised:
        failed_result(
            ModelExecutionResult,
            model_name="fct_orders",
            status=ExecutionStatus.FAILED,
            **test_case.arguments,
        )

    assert str(raised.value) == test_case.expected_message, test_case.description
