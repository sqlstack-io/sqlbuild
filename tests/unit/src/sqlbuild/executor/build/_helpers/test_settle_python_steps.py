"""A cancelled build waiting for its Python steps: how long, and what it reports for each."""

from __future__ import annotations

import queue
import threading
import time
from typing import cast

import pytest

from sqlbuild._native import CompiledObjectKey, CompiledResourceType
from sqlbuild.executor.build._helpers import scheduler
from sqlbuild.executor.build.models import NodeCompletion
from sqlbuild.executor.build.types import ScheduledPythonNodes
from sqlbuild.executor.python_nodes.exceptions import StepCancelled
from sqlbuild.runtime.execution_limits.classes.cancel_scope import CancelScope
from sqlbuild.runtime.execution_limits.main.running_step_scope import running_step_scope
from tests.unit.src.sqlbuild.executor.build._helpers._test_types import SettlePythonStepsTestCase
from tests.unit.src.sqlbuild.executor.build._helpers.helpers import RecordingPythonSteps


@pytest.mark.parametrize(
    "test_case",
    [
        SettlePythonStepsTestCase(
            description="callbacks ending within the step's own grace, past the default wait",
            step_grace_seconds=1.5,
            callback_seconds=0.05,
            ends_after_seconds=0.5,
            external_work="its cancel callback failed (ValueError: no such job)",
            expected_abandoned=False,
            expected_cancelled=(("step", "its cancel callback failed (ValueError: no such job)"),),
        ),
        SettlePythonStepsTestCase(
            description="a step whose callbacks overrun its grace is abandoned, saying so",
            step_grace_seconds=0.2,
            callback_seconds=3.0,
            ends_after_seconds=3.0,
            external_work=None,
            expected_abandoned=True,
            expected_cancelled=(("step", "it was still stopping after its 0.2s cancel grace"),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cancelled_build_when_its_python_step_runs_cancel_callbacks_then_it_waits_their_grace_and_keeps_their_note(
    test_case: SettlePythonStepsTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(scheduler, "CANCEL_GRACE_SECONDS", 0.1)
    key: CompiledObjectKey = CompiledObjectKey(
        resource_type=CompiledResourceType.PYTHON, name="step"
    )
    in_flight: set[CompiledObjectKey] = {key}
    completions: queue.Queue[NodeCompletion] = queue.Queue()
    steps: RecordingPythonSteps = RecordingPythonSteps()
    scope: CancelScope = CancelScope(node="step", grace_seconds=test_case.step_grace_seconds)
    ended: threading.Timer = threading.Timer(
        test_case.ends_after_seconds,
        lambda: completions.put(
            NodeCompletion(
                key=key, error=StepCancelled(node="step", external_work=test_case.external_work)
            )
        ),
    )

    with (
        running_step_scope(scope=scope),
        scope.on_cancel(lambda: time.sleep(test_case.callback_seconds)),
    ):
        ended.start()
        abandoned: bool = scheduler.settle_python_steps(
            python_nodes=cast(ScheduledPythonNodes, steps),
            completions=completions,
            in_flight=in_flight,
            finish=in_flight.discard,
        )
    ended.cancel()

    assert abandoned == test_case.expected_abandoned
    assert tuple(steps.cancelled) == test_case.expected_cancelled
