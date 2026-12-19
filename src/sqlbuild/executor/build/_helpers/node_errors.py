"""The node boundary's rule: which errors fail one node and which stop the whole build."""

from __future__ import annotations

import builtins
from types import TracebackType
from typing import Any

from sqlbuild._native import CompiledObjectKey, CompiledResourceType, PlanOutput, SourceEntry
from sqlbuild.compiler.python_nodes.types import PythonNodeKind
from sqlbuild.executor.build.models import FunctionExecutionResult, SeedExecutionResult
from sqlbuild.executor.build.types import BuildNodeResult
from sqlbuild.executor.load.main._resource_kind import load_resource_kind
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.python_nodes.models import PythonNodeExecutionResult
from sqlbuild.executor.run.models import ModelExecutionResult
from sqlbuild.executor.run.types import ExecutionPhase
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.testing.models import SqlTestExecutionResult
from sqlbuild.runtime.contracts.types import ExecutionResourceKind
from sqlbuild.runtime.execution_limits.exceptions import ExecutionDurationLimitError

_OWN_PACKAGE: str = "sqlbuild"


def stops_build(error: BaseException) -> bool:
    """Whether `error` ends the build: an interrupt, a control signal or the build's time limit."""

    return not isinstance(error, Exception) or isinstance(error, ExecutionDurationLimitError)


def node_error_reason(error: BaseException) -> str | None:
    """The text before a node error's message: its type, and where SQLBuild's own code raised it."""

    name: str = type(error).__name__
    place: str | None = _own_code_place(error)
    if place is not None:
        return f"{name} raised in SQLBuild's own code at {place}"
    return name if str(error).strip() else None


def failed_node_result(
    *,
    key: CompiledObjectKey,
    plan: PlanOutput,
    reason: str | None = None,
    error: BaseException | None = None,
    code: str,
    phase: ExecutionPhase | None = None,
    rows: int | None = None,
) -> BuildNodeResult:
    """The failed result of the node's own kind, with `rows` written when its kind counts them."""

    said: dict[str, Any] = {"reason": reason, "error": error, "code": code, "phase": phase}
    if key.resource_type == CompiledResourceType.SEED:
        return failed_result(SeedExecutionResult, seed_name=key.name, **said)
    if key.resource_type == CompiledResourceType.SOURCE:
        source: SourceEntry = plan.source_map[key.name]
        return failed_result(
            LoadExecutionResult,
            source_name=source.name,
            loader_name=source.loader or "",
            target=source.table or source.name,
            resource_kind=load_resource_kind(source),
            rows_affected=rows,
            **said,
        )
    if key.resource_type in {CompiledResourceType.LOAD, CompiledResourceType.SINK}:
        return failed_result(
            LoadExecutionResult,
            source_name=key.name,
            loader_name="",
            target=key.name,
            resource_kind=(
                ExecutionResourceKind.LOAD
                if key.resource_type == CompiledResourceType.LOAD
                else ExecutionResourceKind.SINK
            ),
            rows_affected=rows,
            **said,
        )
    if key.resource_type in {CompiledResourceType.UDF, CompiledResourceType.TABLE_FN}:
        return failed_result(
            FunctionExecutionResult,
            function_name=key.name,
            function_kind=str(key.resource_type),
            **said,
        )
    if key.resource_type == CompiledResourceType.SQL_TEST:
        return failed_result(SqlTestExecutionResult, test_name=key.name, **said)
    if key.resource_type == CompiledResourceType.PYTHON:
        return failed_result(
            PythonNodeExecutionResult, node_name=key.name, kind=PythonNodeKind.ASSET, **said
        )
    return failed_result(ModelExecutionResult, model_name=key.name, rows_affected=rows, **said)


def _own_code_place(error: BaseException) -> str | None:
    """`module:line` where SQLBuild's own code raised a built-in error other than `OSError`."""

    if type(error) is not getattr(builtins, type(error).__name__, None) or isinstance(
        error, OSError
    ):
        return None
    traceback: TracebackType | None = error.__traceback__
    if traceback is None:
        return None
    while traceback.tb_next is not None:
        traceback = traceback.tb_next
    module: str = str(traceback.tb_frame.f_globals.get("__name__", ""))
    if module != _OWN_PACKAGE and not module.startswith(f"{_OWN_PACKAGE}."):
        return None
    return f"{module}:{traceback.tb_lineno}"
