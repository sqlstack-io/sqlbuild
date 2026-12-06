"""Build executor domain types."""

from __future__ import annotations

from enum import StrEnum
from typing import TYPE_CHECKING, Any, Protocol

if TYPE_CHECKING:
    from sqlbuild._native import ModelPlanEntry, SeedPlanEntry
    from sqlbuild.executor.build.models import FunctionExecutionResult, SeedExecutionResult
    from sqlbuild.executor.load.models import LoadExecutionResult
    from sqlbuild.executor.run.models import ModelExecutionResult
    from sqlbuild.executor.testing.models import SqlTestExecutionResult

from sqlbuild.executor.scheduling.types import ExecutionStatus as ExecutionStatus
from sqlbuild.runtime.contracts.types import ExecutionResourceKind as ExecutionResourceKind

type BuildNodeResult = (
    ModelExecutionResult
    | SeedExecutionResult
    | FunctionExecutionResult
    | SqlTestExecutionResult
    | LoadExecutionResult
)
"""One build node's result, of the node's own kind."""


class BeforeNodeWriteCallback(Protocol):
    """Called before a model or seed changes its relation; raising fails that node."""

    def __call__(self, *, entry: ModelPlanEntry | SeedPlanEntry, connection: Any) -> None: ...


class BuildStatus(StrEnum):
    SUCCESS = "success"
    FAILED = "failed"
