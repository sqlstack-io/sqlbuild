"""Clone execution types."""

from __future__ import annotations

from enum import StrEnum
from typing import TYPE_CHECKING, Protocol

from sqlbuild._native import (
    CloneSourcePlanEntry,
    FunctionPlanEntry,
    ModelPlanEntry,
    SeedPlanEntry,
)

if TYPE_CHECKING:
    from sqlbuild.executor.clone.models import CloneItemResult


type CloneEntry = CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry | FunctionPlanEntry


class CloneItemCallback(Protocol):
    def __call__(self, *, index: int, total: int, item: CloneItemResult) -> None: ...


class CloneItemStartCallback(Protocol):
    def __call__(self, *, name: str) -> None: ...


class ClonePhaseCallback(Protocol):
    """Told each preparation step the clone finished, its seconds and how much it covered."""

    def __call__(self, *, phase: str, seconds: float, count: int) -> None: ...


class CloneFingerprintProgressCallback(Protocol):
    def __call__(
        self, *, completed: int, total: int, pending_identities: tuple[str, ...]
    ) -> None: ...


class CloneStatus(StrEnum):
    SUCCESS = "success"
    WARNING = "warning"
    FAILED = "failed"


class CloneAction(StrEnum):
    CLONED = "cloned"
    COPIED = "copied"
    RECREATED_VIEW = "recreated_view"
    RECREATED_FUNCTION = "recreated_function"
    WARNING_MISSING_SOURCE = "warning_missing_source"
    SKIPPED_MISSING_DEPENDENCY = "skipped_missing_dependency"
    SKIPPED_STALE_INPUT = "skipped_stale_input"
    FAILED = "failed"
