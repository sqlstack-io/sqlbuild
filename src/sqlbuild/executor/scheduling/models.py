"""Scheduling models for lifecycle-aware mixed execution."""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
from typing import Any, TypedDict

from sqlbuild._native import FailureRecord
from sqlbuild.compiler.python_nodes.types import SkipMode
from sqlbuild.executor.scheduling.types import LifecycleNodeStatus


@dataclass(frozen=True)
class LifecycleExecutionNode:
    """One schedulable lifecycle execution node."""

    name: str
    kind: str
    upstream_names: tuple[str, ...] = field(default_factory=tuple)
    payload: Any | None = None


@dataclass(frozen=True)
class LifecycleNodeResult:
    """Generic lifecycle scheduler result for one node."""

    name: str
    kind: str
    status: LifecycleNodeStatus
    error_message: str | None = None
    skip_reason: str | None = None
    skip_mode: SkipMode | None = None
    failure: FailureRecord | None = field(default=None, compare=False, repr=False)


@dataclass(frozen=True)
class LifecycleSchedulerResult:
    """Result bundle for one serial lifecycle scheduler run."""

    results: tuple[LifecycleNodeResult, ...]


class CarriedFailure(TypedDict, total=False):
    """The `failed_result` arguments that carry another failed result's reason."""

    failure: FailureRecord
    reason: str | None


@dataclass(frozen=True, slots=True)
class FailureInputs:
    """What a failure site says about why its node failed."""

    code_path: str
    reason: str | None = None
    error: BaseException | None = None
    phase: Enum | str | None = None
    code: str | None = None
    detail: str | None = None
    failure: FailureRecord | None = None
