"""The node boundary's rule for errors that stop the whole run."""

from __future__ import annotations

from dagnet.runtime.execution_limits.exceptions import ExecutionDurationLimitError


def stops_build(error: BaseException) -> bool:
    """Whether `error` ends the build: an interrupt, a control signal or the build's time limit."""

    return not isinstance(error, Exception) or isinstance(error, ExecutionDurationLimitError)
