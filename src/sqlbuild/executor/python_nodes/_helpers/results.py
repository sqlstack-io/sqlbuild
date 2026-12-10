"""Result normalization and fan-in policy helpers for Python DAG nodes."""

from __future__ import annotations

import traceback

from sqlbuild._native import redact_diagnostic_text
from sqlbuild.compiler.python_nodes.types import (
    PythonNodeKind,
    PythonNodeStatus,
)
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.python_nodes.constants import (
    ERROR_DETAIL_CHARS,
    ERROR_SUMMARY_CHARS,
    ERROR_SUMMARY_CUT,
    TRACEBACK_ELIDED,
    TRACEBACK_HEADER,
)
from sqlbuild.executor.python_nodes.models import (
    PythonCheckResult,
    PythonNodeExecutionResult,
    PythonNodeResult,
    PythonNodeSkipResult,
)
from sqlbuild.executor.scheduling.main._carried_failure import carried_failure
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.main._node_error_code import node_error_code
from sqlbuild.executor.scheduling.models import LifecycleNodeResult
from sqlbuild.executor.scheduling.types import LifecycleNodeStatus
from sqlbuild.python_nodes.types import PythonCheckSeverity


def normalize_python_check_return(
    *,
    returned: object,
    default_severity: PythonCheckSeverity,
) -> PythonCheckResult:
    """Normalize a raw Python check return value into a check result."""

    if isinstance(returned, PythonCheckResult):
        return returned
    if isinstance(returned, bool):
        return PythonCheckResult(
            passed=returned,
            severity=default_severity,
        )
    raise ExecutorInputError("Python checks must return PythonCheckResult, True, or False")


def normalize_python_node_return(
    *,
    node_name: str,
    kind: PythonNodeKind,
    returned: object,
) -> PythonNodeExecutionResult:
    """Normalize a raw Python-node return value into an execution result."""

    if isinstance(returned, PythonNodeSkipResult):
        return PythonNodeExecutionResult(
            node_name=node_name,
            kind=kind,
            status=PythonNodeStatus.SKIPPED,
            metadata=returned.metadata,
            skip_mode=returned.mode,
            skip_reason=returned.reason,
        )
    if isinstance(returned, PythonNodeResult):
        return PythonNodeExecutionResult(
            node_name=node_name,
            kind=kind,
            status=PythonNodeStatus.SUCCESS,
            payload=returned.payload,
            metadata=returned.metadata,
            materialized=returned.materialized,
        )
    return PythonNodeExecutionResult(
        node_name=node_name,
        kind=kind,
        status=PythonNodeStatus.SUCCESS,
        payload=returned,
    )


def loader_python_result(
    *,
    result: LifecycleNodeResult | LoadExecutionResult,
    node_name: str,
    payload: LoadExecutionResult | None = None,
) -> PythonNodeExecutionResult:
    """A loader's lifecycle or load result as its Python node's, carrying a failure's record."""

    if result.status == LifecycleNodeStatus.FAILED:
        return failed_result(
            PythonNodeExecutionResult,
            node_name=node_name,
            kind=PythonNodeKind.LOADER,
            payload=payload,
            **carried_failure(result),
        )
    return PythonNodeExecutionResult(
        node_name=node_name,
        kind=PythonNodeKind.LOADER,
        status=(
            PythonNodeStatus.SUCCESS
            if result.status == LifecycleNodeStatus.SUCCESS
            else PythonNodeStatus.SKIPPED
        ),
        payload=payload,
        error_message=result.error_message,
        skip_reason=result.skip_reason,
        skip_mode=result.skip_mode,
        skipped_because_of=result.skipped_because_of,
    )


def build_python_node_failure_result(
    *,
    node_name: str,
    kind: PythonNodeKind,
    error: BaseException,
) -> PythonNodeExecutionResult:
    """Normalize an exception into a failed Python-node execution result."""

    return failed_result(
        PythonNodeExecutionResult,
        error=error,
        code=node_error_code(error),
        detail=traceback_tail(error=error),
        node_name=node_name,
        kind=kind,
    )


def traceback_tail(*, error: BaseException) -> str:
    """Return the error's redacted traceback, cut to its exception and last frames if too long."""

    text: str = redact_diagnostic_text("".join(traceback.format_exception(error)))
    if len(text) <= ERROR_DETAIL_CHARS:
        return text
    raised: str = redact_diagnostic_text("".join(traceback.format_exception_only(error)))
    frames: list[str] = text.removesuffix(raised).splitlines(keepends=True)
    if len(raised) > ERROR_SUMMARY_CHARS:
        raised = raised[: ERROR_SUMMARY_CHARS - len(ERROR_SUMMARY_CUT)] + ERROR_SUMMARY_CUT
    elided: str = TRACEBACK_ELIDED.format(count=len(frames))
    room: int = ERROR_DETAIL_CHARS - len(TRACEBACK_HEADER) - len(elided) - len(raised)
    kept: list[str] = []
    for line in reversed(frames):
        if len(line) > room:
            break
        kept.append(line)
        room -= len(line)
    kept.reverse()
    if len(kept) == len(frames):
        return "".join(kept) + raised
    elided = TRACEBACK_ELIDED.format(count=len(frames) - len(kept))
    return TRACEBACK_HEADER + elided + "".join(kept) + raised
