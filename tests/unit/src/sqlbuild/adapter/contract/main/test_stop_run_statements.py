from __future__ import annotations

import time

import pytest

from sqlbuild.adapter.contract.exceptions import RunStatementsUnconfirmedError
from sqlbuild.adapter.contract.main.stop_run_statements import stop_run_statements
from sqlbuild.adapter.contract.models import RunStatementsCancellation
from tests.unit.src.sqlbuild.adapter.contract.main._test_types import StopRunStatementsTestCase


@pytest.mark.parametrize(
    "test_case",
    [
        StopRunStatementsTestCase(
            description="a run with nothing left running is confirmed without cancelling",
            listings=((),),
            expected_confirmed=True,
            expected_cancelled=(),
            expected_reason=None,
        ),
        StopRunStatementsTestCase(
            description="a statement still listed after its cancel is asked again",
            listings=(("q1", "q2"), ("q1", "q2"), ("q2",), ()),
            expected_confirmed=True,
            expected_cancelled=("q1", "q2", "q1", "q2", "q2"),
            expected_reason=None,
        ),
        StopRunStatementsTestCase(
            description="a statement the run submits while the check waits is cancelled too",
            listings=(("q1",), ("q3",), ()),
            expected_confirmed=True,
            expected_cancelled=("q1", "q3"),
            expected_reason=None,
        ),
        StopRunStatementsTestCase(
            description="statements still running at the deadline fail closed with how many",
            listings=(("q1",),),
            expected_confirmed=False,
            expected_cancelled=("q1", "q1", "q1"),
            expected_reason=(
                "can't confirm run 0193f1d2-orders-run's warehouse statements stopped: "
                "1 still running 3 s after they were cancelled"
            ),
        ),
        StopRunStatementsTestCase(
            description="a warehouse error while listing fails closed with its message",
            listings=(),
            list_error=PermissionError("access denied to query history"),
            expected_confirmed=False,
            expected_cancelled=(),
            expected_reason=(
                "can't confirm run 0193f1d2-orders-run's warehouse statements stopped: "
                "access denied to query history"
            ),
        ),
        StopRunStatementsTestCase(
            description="an adapter's own complete reason is reported as it is",
            listings=(),
            list_error=RunStatementsUnconfirmedError("grant MONITOR to the worker"),
            expected_confirmed=False,
            expected_cancelled=(),
            expected_reason="grant MONITOR to the worker",
        ),
        StopRunStatementsTestCase(
            description="a run ID that can't be written into SQL as it is never reaches the list",
            run_id="run'; DROP TABLE orders; --",
            listings=(),
            expected_confirmed=False,
            expected_cancelled=(),
            expected_reason=(
                "can't confirm warehouse statements stopped: "
                "\"run'; DROP TABLE orders; --\" isn't a run ID"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_run_statements_when_stopping_then_confirms_only_once_none_runs(
    test_case: StopRunStatementsTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    clock: list[float] = [0.0]
    monkeypatch.setattr(time, "monotonic", lambda: clock[0])
    monkeypatch.setattr(time, "sleep", lambda seconds: clock.__setitem__(0, clock[0] + seconds))
    looks: list[tuple[str, ...]] = list(test_case.listings)
    cancelled: list[str] = []

    def list_running() -> tuple[str, ...]:
        if test_case.list_error is not None:
            raise test_case.list_error
        return looks.pop(0) if len(looks) > 1 else looks[0]

    result: RunStatementsCancellation = stop_run_statements(
        run_id=test_case.run_id,
        statements="warehouse statements",
        list_running=list_running,
        cancel=cancelled.append,
        confirm_seconds=3,
        poll_seconds=1,
    )

    assert result == RunStatementsCancellation(
        confirmed=test_case.expected_confirmed,
        cancelled=len(set(test_case.expected_cancelled)),
        reason=test_case.expected_reason,
    )
    assert tuple(cancelled) == test_case.expected_cancelled
