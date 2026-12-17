"""Build executor domain types."""

from __future__ import annotations

from enum import StrEnum
from typing import TYPE_CHECKING, Any, Protocol

if TYPE_CHECKING:
    from collections.abc import Mapping

    from sqlbuild._native import CompiledObjectKey, ModelPlanEntry, SeedPlanEntry
    from sqlbuild.executor.auditing.models import AuditExecutionResult
    from sqlbuild.executor.build.models import FunctionExecutionResult, SeedExecutionResult
    from sqlbuild.executor.load.models import LoadExecutionResult
    from sqlbuild.executor.python_nodes.classes.read_side_python_execution_tracker import (
        ReadSidePythonExecutionTracker,
    )
    from sqlbuild.executor.python_nodes.models import PythonNodeExecutionResult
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
    | PythonNodeExecutionResult
)

type NodeDeps = Mapping[CompiledObjectKey, tuple[CompiledObjectKey, ...]]

type ScheduledResult = BuildNodeResult | AuditExecutionResult

type ScheduledPythonNodes = ReadSidePythonExecutionTracker


class BeforeNodeWriteCallback(Protocol):
    """Called before a model or seed changes its relation; raising fails that node."""

    def __call__(self, *, entry: ModelPlanEntry | SeedPlanEntry, connection: Any) -> None: ...


class BuildStatus(StrEnum):
    SUCCESS = "success"
    FAILED = "failed"
