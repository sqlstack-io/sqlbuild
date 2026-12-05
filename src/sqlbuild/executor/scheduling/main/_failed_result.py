"""Build a failed node result that says why it failed: the one way any failed result is built."""

from __future__ import annotations

import dataclasses
import sys
from enum import Enum
from typing import Any

from sqlbuild._native import FailureRecord

_RECORD_FIELDS: frozenset[str] = frozenset(
    {"failure", "error_message", "message", "error_code", "failed_phase", "error_detail"}
)


def failed_result[ResultT](
    target: type[ResultT] | ResultT,
    *,
    node: str,
    reason: str | None = None,
    error: BaseException | None = None,
    phase: Enum | str | None = None,
    code: str | None = None,
    detail: str | None = None,
    **fields: Any,
) -> ResultT:
    """`target` built as failed, or a copy of the result `target` made failed, with its `FailureRecord`.

    The record's reason fills the result's message field; `code`, `phase` and `detail` fill the
    result's own fields where it has them. Raises `FailureRecordError` when neither `reason` nor
    `error` says why `node` failed, naming the caller.
    """

    caller = sys._getframe(1)
    record: FailureRecord = FailureRecord(
        node=node,
        code_path=f"{caller.f_globals.get('__name__', '?')}.{caller.f_code.co_qualname}",
        reason=reason,
        error=error,
        phase=None if phase is None else str(getattr(phase, "value", phase)),
        code=code,
        detail=detail,
    )
    passed: set[str] = _RECORD_FIELDS & fields.keys()
    if passed:
        raise TypeError(f"failed_result sets {', '.join(sorted(passed))} from the failure record")
    result_type: type[Any] = target if isinstance(target, type) else type(target)
    names: set[str] = {result_field.name for result_field in dataclasses.fields(result_type)}
    filled: dict[str, Any] = {**fields, "failure": record}
    filled["error_message" if "error_message" in names else "message"] = record.reason
    if code is not None and "error_code" in names:
        filled["error_code"] = code
    if phase is not None and "failed_phase" in names:
        filled["failed_phase"] = phase
    if record.detail is not None and "error_detail" in names:
        filled["error_detail"] = record.detail
    if isinstance(target, type):
        return target(**filled)
    return dataclasses.replace(target, **filled)
