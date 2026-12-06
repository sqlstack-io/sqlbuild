"""The `FailureRecord` of a node failure kept outside a node result, such as in a Recall row."""

from __future__ import annotations

import sys
from types import FrameType

from sqlbuild._native import FailureRecord
from sqlbuild.executor.scheduling._helpers.failed_results import record_failure
from sqlbuild.executor.scheduling.models import FailureInputs


def failure_record(
    *, node: str, reason: str | None = None, error: BaseException | None = None
) -> FailureRecord:
    """Why `node` failed; raises `FailureRecordError`, naming the caller, when nothing says why."""

    caller: FrameType = sys._getframe(1)
    return record_failure(
        node=node,
        inputs=FailureInputs(
            code_path=f"{caller.f_globals.get('__name__', '?')}.{caller.f_code.co_qualname}",
            reason=reason,
            error=error,
        ),
        earlier=None,
    )
