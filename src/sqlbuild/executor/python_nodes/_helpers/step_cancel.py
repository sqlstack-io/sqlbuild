"""A step's cancel scope: its grace, its callback log lines, and how a cancelled call ends."""

from __future__ import annotations

from collections.abc import Callable

from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.types import LogLevel
from sqlbuild.executor.python_nodes.exceptions import StepCancelled
from sqlbuild.executor.python_nodes.models import PythonNodeRuntime
from sqlbuild.python_nodes.models import AssetDefinition
from sqlbuild.runtime.execution_limits._helpers.running import running_steps
from sqlbuild.runtime.execution_limits.classes.cancel_scope import CancelScope


def cancel_scope(
    *,
    name: str,
    declared: AssetDefinition | None,
    runtime: PythonNodeRuntime,
    recorder: StatementRecorder,
) -> CancelScope:
    """The step's scope: its own `cancel_grace`, else the run's, logging on its node."""

    seconds: float | None = None if declared is None else declared.cancel_grace_seconds
    return CancelScope(
        node=name,
        grace_seconds=runtime.cancel_grace_seconds if seconds is None else seconds,
        grace_limit=runtime.cancel_grace_limit,
        log=lambda level, message: recorder.log(message=message, level=LogLevel(level)),
        on_stopping=None
        if runtime.on_stopping is None
        else lambda node, grace: runtime.on_stopping((node,), grace),
    )


def run_cancellable[ResultT](scope: CancelScope, call: Callable[[], ResultT]) -> ResultT:
    """Run `call` where a cancel reaches its callbacks; an interrupted step ends cancelled.

    Any cause that stops steps (a run cancel, a timeout, a lost server) calls `scope.cancel()`;
    this then waits within the scope's grace for the callbacks before ending the step. A step
    that returns keeps its result unless its callbacks ran, since then its work was cut short.
    """

    running_steps.enter(scope)
    try:
        try:
            result: ResultT = call()
        except BaseException as error:
            if scope.cancelled:
                raise StepCancelled(node=scope.node, external_work=scope.settle()) from error
            raise
        if scope.ran_callbacks:
            raise StepCancelled(node=scope.node, external_work=scope.settle())
        return result
    finally:
        running_steps.leave(scope)
