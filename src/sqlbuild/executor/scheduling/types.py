"""Executor scheduling types."""

from __future__ import annotations

from enum import StrEnum
from typing import TYPE_CHECKING, Protocol, TypedDict

if TYPE_CHECKING:
    from sqlbuild._native import FailureRecord


class WorkerSuccessBuilder[KeyT, ResultT, CompletionT](Protocol):
    def __call__(self, *, key: KeyT, result: ResultT) -> CompletionT: ...


class WorkerFailureBuilder[KeyT, CompletionT](Protocol):
    def __call__(self, *, key: KeyT, error: BaseException) -> CompletionT: ...


class CarriedFailure(TypedDict, total=False):
    """The `failed_result` arguments that carry another failed result's reason."""

    failure: FailureRecord
    reason: str | None


class ExecutionStatus(StrEnum):
    SUCCESS = "success"
    FAILED = "failed"
    SKIPPED = "skipped"


class LifecycleNodeStatus(StrEnum):
    """Generic lifecycle scheduler node status."""

    SUCCESS = "success"
    FAILED = "failed"
    SKIPPED = "skipped"
