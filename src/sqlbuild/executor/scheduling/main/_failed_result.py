"""Build a failed node result that says why it failed: the one way any failed result is built."""

from __future__ import annotations

import sys
from enum import Enum
from types import FrameType
from typing import Any, overload

from sqlbuild._native import FailureRecord
from sqlbuild.executor.scheduling._helpers.failed_results import build_failed_result
from sqlbuild.executor.scheduling.models import FailureInputs


@overload
def failed_result[ResultT](
    target: type[ResultT],
    /,
    *,
    reason: str | None = None,
    error: BaseException | None = None,
    phase: Enum | str | None = None,
    code: str | None = None,
    detail: str | None = None,
    failure: FailureRecord | None = None,
    **fields: Any,
) -> ResultT: ...


@overload
def failed_result[ResultT](
    target: ResultT,
    /,
    *,
    reason: str | None = None,
    error: BaseException | None = None,
    phase: Enum | str | None = None,
    code: str | None = None,
    detail: str | None = None,
    failure: FailureRecord | None = None,
    **fields: Any,
) -> ResultT: ...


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
    """`target`, or a copy of the result `target`, built as failed with the record of why."""

    caller: FrameType = sys._getframe(1)
    inputs: FailureInputs = FailureInputs(
        code_path=f"{caller.f_globals.get('__name__', '?')}.{caller.f_code.co_qualname}",
        reason=reason,
        error=error,
        phase=phase,
        code=code,
        detail=detail,
        failure=failure,
    )
    return build_failed_result(target=target, inputs=inputs, fields=fields)
