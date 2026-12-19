"""A step's cancel callbacks: when they run, in what order, for how long, and what they report."""

from __future__ import annotations

import importlib
import subprocess
import threading
import time

import pytest

from sqlbuild.executor.python_nodes._helpers.step_cancel import run_cancellable
from sqlbuild.executor.python_nodes.exceptions import StepCancelled
from sqlbuild.runtime.execution_limits.classes.cancel_scope import CancelScope
from sqlbuild.runtime.execution_limits.main.cancel_running_statements import (
    cancel_running_statements,
)
from sqlbuild.runtime.execution_limits.main.tracked_statement_connection import (
    tracked_statement_connection,
)
from tests.unit.src.sqlbuild.adapter.contract.classes.base_adapter.helpers import (
    RecordingBaseAdapter,
    RecordingConnection,
)
from tests.unit.src.sqlbuild.runtime.execution_limits._test_types import (
    BlockedStepCancelTestCase,
    CallbackStatementTestCase,
    CancelCleanupTestCase,
    CancelGraceCapTestCase,
    ReturnedStepTestCase,
    StoppingReportTestCase,
    TerminatedTransactionTestCase,
)
from tests.unit.src.sqlbuild.runtime.execution_limits.helpers import (
    FakeCancellingAdapter,
    PlaceholderConnection,
    cancel_inside_callback_block,
    cancel_without_callbacks,
    failing_callback,
    overrunning_callback,
    register_after_cancel,
)


@pytest.mark.parametrize(
    "test_case",
    [
        BlockedStepCancelTestCase(
            description="inner first, then outer, then one registered after the cancel",
            expected_called=("inner", "outer", "after"),
            expected_external_work=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_step_blocked_in_a_subprocess_when_the_run_is_cancelled_then_its_callbacks_stop_it(
    test_case: BlockedStepCancelTestCase,
) -> None:
    scope: CancelScope = CancelScope(node="follow", grace_seconds=5.0)
    called: list[tuple[str, float]] = []
    cancelled_at: list[float] = []

    def step() -> str:
        process: subprocess.Popen[bytes] = subprocess.Popen(["sleep", "60"])
        with scope.on_cancel(lambda: called.append(("outer", time.monotonic()))):
            with scope.on_cancel(
                lambda: (called.append(("inner", time.monotonic())), process.terminate())
            ):
                _ = process.wait()
        with scope.on_cancel(lambda: called.append(("after", time.monotonic()))):
            pass
        return "done"

    def cancel_soon() -> None:
        time.sleep(0.3)
        cancelled_at.append(time.monotonic())
        cancel_running_statements()

    canceller: threading.Thread = threading.Thread(target=cancel_soon)
    canceller.start()
    with pytest.raises(StepCancelled) as raised:
        _ = run_cancellable(scope=scope, call=step)
    canceller.join()

    assert tuple(name for name, _ in called) == test_case.expected_called
    assert called[0][1] - cancelled_at[0] < 1.0
    assert raised.value.external_work == test_case.expected_external_work


@pytest.mark.parametrize(
    "test_case",
    [
        CancelCleanupTestCase(
            description="callbacks that finish leave no note",
            grace_seconds=2.0,
            callbacks=(lambda: None,),
            expected_note_prefix=None,
        ),
        CancelCleanupTestCase(
            description="a failed callback says external work may still run",
            grace_seconds=2.0,
            callbacks=(failing_callback,),
            expected_note_prefix="its cancel callback failed (ValueError: no such job)",
        ),
        CancelCleanupTestCase(
            description="callbacks still running at the grace's end say so",
            grace_seconds=0.2,
            callbacks=(overrunning_callback,),
            expected_note_prefix="it was still stopping after its 0.2s cancel grace",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_cancel_callbacks_when_a_step_is_cancelled_then_it_reports_unfinished_cleanup(
    test_case: CancelCleanupTestCase,
) -> None:
    scope: CancelScope = CancelScope(node="step", grace_seconds=test_case.grace_seconds)

    def step() -> None:
        for callback in test_case.callbacks:
            with scope.on_cancel(callback):
                scope.cancel()
                time.sleep(0.05)

    with pytest.raises(StepCancelled) as raised:
        run_cancellable(scope=scope, call=step)

    assert raised.value.external_work == test_case.expected_note_prefix


@pytest.mark.parametrize(
    "test_case",
    [ReturnedStepTestCase(description="a cancel that starts no callback", expected_result="done")],
    ids=lambda case: case.description,
)
def test_given_a_step_without_callbacks_when_cancelled_after_it_returns_then_it_keeps_its_result(
    test_case: ReturnedStepTestCase,
) -> None:
    scope: CancelScope = CancelScope(node="step", grace_seconds=1.0)

    def step() -> str:
        scope.cancel()
        return "done"

    assert run_cancellable(scope=scope, call=step) == test_case.expected_result


@pytest.mark.parametrize(
    "test_case",
    [
        CancelGraceCapTestCase(
            description="a long grace is kept while the worker has its server",
            grace_seconds=600.0,
            limit=None,
            expected_grace_seconds=600.0,
        ),
        CancelGraceCapTestCase(
            description="a lost server caps the grace at the time it has left",
            grace_seconds=600.0,
            limit=7.0,
            expected_grace_seconds=7.0,
        ),
        CancelGraceCapTestCase(
            description="a cap longer than the grace changes nothing",
            grace_seconds=30.0,
            limit=120.0,
            expected_grace_seconds=30.0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_grace_limit_when_cancelling_then_the_grace_is_capped(
    test_case: CancelGraceCapTestCase,
) -> None:
    scope: CancelScope = CancelScope(
        node="step", grace_seconds=test_case.grace_seconds, grace_limit=lambda: test_case.limit
    )

    scope.cancel()

    assert scope.grace_seconds == test_case.expected_grace_seconds


@pytest.mark.parametrize(
    "test_case",
    [
        StoppingReportTestCase(
            description="a cancel inside a callback's block reports the whole grace once",
            steps=cancel_inside_callback_block,
            expected_nodes=("sync",),
            expected_left_seconds=(2.0,),
        ),
        StoppingReportTestCase(
            description="a callback registered after the cancel reports the grace left once",
            steps=register_after_cancel,
            expected_nodes=("sync",),
            expected_left_seconds=(1.5,),
        ),
        StoppingReportTestCase(
            description="a cancel that starts no callback reports nothing",
            steps=cancel_without_callbacks,
            expected_nodes=(),
            expected_left_seconds=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cancelled_step_when_its_callbacks_start_then_it_reports_stopping_once(
    test_case: StoppingReportTestCase,
) -> None:
    reports: list[tuple[str, float]] = []
    scope: CancelScope = CancelScope(
        node="sync",
        grace_seconds=2.0,
        on_stopping=lambda node, left: reports.append((node, left)),
    )

    test_case.steps(scope)

    assert tuple(node for node, _ in reports) == test_case.expected_nodes
    assert [left for _, left in reports] == pytest.approx(
        list(test_case.expected_left_seconds), abs=0.15
    )


@pytest.mark.parametrize(
    "test_case",
    [
        CallbackStatementTestCase(
            description="the SQL a callback runs to stop remote work",
            expected_interrupted=False,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_cancel_callback_running_sql_when_the_cancel_repeats_then_its_statement_runs_on(
    test_case: CallbackStatementTestCase,
) -> None:
    scope: CancelScope = CancelScope(node="step", grace_seconds=2.0)
    adapter: FakeCancellingAdapter = FakeCancellingAdapter(result=True, asynchronous=False)
    in_callback: threading.Event = threading.Event()

    def stop_remote_job() -> None:
        with tracked_statement_connection(adapter=adapter, connection=PlaceholderConnection()):
            in_callback.set()
            time.sleep(0.3)

    def step() -> None:
        with scope.on_cancel(stop_remote_job):
            cancel_running_statements()
            assert in_callback.wait(timeout=2)
            cancel_running_statements()

    with pytest.raises(StepCancelled):
        run_cancellable(scope=scope, call=step)

    assert adapter.interrupted.is_set() == test_case.expected_interrupted


@pytest.mark.parametrize(
    "test_case",
    [
        TerminatedTransactionTestCase(
            description="SIGTERM reaches a step before the watcher polls",
            expected_sql=("BEGIN", "ROLLBACK"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_termination_before_execute_when_a_step_unwinds_then_it_cancels_and_rolls_back(
    test_case: TerminatedTransactionTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    adapter: RecordingBaseAdapter = RecordingBaseAdapter()
    connection: RecordingConnection = RecordingConnection()
    scope: CancelScope = CancelScope(node="step", grace_seconds=2.0)
    stopped: threading.Event = threading.Event()
    terminated: threading.Event = threading.Event()
    monkeypatch.setattr(
        importlib.import_module(
            "sqlbuild.runtime.execution_limits.main.tracked_statement_connection"
        ),
        "termination_requested",
        terminated.is_set,
    )

    def step() -> None:
        with adapter.transaction(connection), scope.on_cancel(stopped.set):
            terminated.set()
            _ = adapter.execute(connection=connection, sql="SELECT 1")

    with pytest.raises(StepCancelled):
        run_cancellable(scope=scope, call=step)

    assert stopped.is_set()
    assert tuple(connection.executed_sql) == test_case.expected_sql
