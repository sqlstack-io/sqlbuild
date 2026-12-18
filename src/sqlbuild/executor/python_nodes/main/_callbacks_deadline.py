"""Public executor entrypoint to tell how long a cancel waits for steps' cancel callbacks."""

from __future__ import annotations

from collections.abc import Iterable

from sqlbuild.executor.python_nodes.constants import STEP_SETTLE_SECONDS
from sqlbuild.runtime.execution_limits.main.running_step import running_step


def callbacks_deadline(steps: Iterable[str]) -> float:
    """When the steps' started cancel callbacks run out of grace and settle; never if none did."""

    ends: list[float] = [
        end
        for step in steps
        if (scope := running_step(node=step)) is not None
        and scope.ran_callbacks
        and (end := scope.deadline()) is not None
    ]
    return max(ends) + STEP_SETTLE_SECONDS if ends else float("-inf")
