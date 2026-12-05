"""Build a failed node result that says why it failed: the one way any failed result is built."""

from __future__ import annotations

import sys
from enum import Enum
from typing import Any

from sqlbuild._native import FailureRecord
from sqlbuild.executor.scheduling._helpers.failed_results import (
    FailureInputs,
    build_failed_result,
)


def failed_result[ResultT](
    target: type[ResultT] | ResultT,
    /,
    *,
    reason: str | None = None,
    error: BaseException | None = None,
    phase: Enum | str | None = None,
    code: str | None = None,
    detail: str | None = None,
    failure: FailureRecord | None = None,
    **fields: Any,
) -> ResultT:
    """`target` built as failed, or a copy of the result `target` made failed, with its record.

    The record's reason fills the result's message; `code`, `phase` and `detail` fill the
    result's own fields where it has them. A copy keeps the phase, code and detail its earlier
    record had unless they are passed. `failure` passes an existing record through instead.
    Raises `FailureRecordError`, naming the caller, when nothing says why the node failed.
    """

    caller = sys._getframe(1)
    inputs: FailureInputs = FailureInputs(
        code_path=f"{caller.f_globals.get('__name__', '?')}.{caller.f_code.co_qualname}",
        reason=reason,
        error=error,
        phase=phase,
        code=code,
        detail=detail,
        failure=failure,
    )
    return build_failed_result(target, inputs, fields)
