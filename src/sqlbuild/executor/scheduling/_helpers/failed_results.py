"""A failed node result built with the `FailureRecord` that says why it failed."""

from __future__ import annotations

import dataclasses
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from enum import Enum
from typing import Any

from sqlbuild._native import FailureRecord
from sqlbuild.compiler.python_nodes.types import PythonNodeStatus
from sqlbuild.executor.build.models import FunctionExecutionResult, SeedExecutionResult
from sqlbuild.executor.clone.models import CloneItemResult
from sqlbuild.executor.clone.types import CloneAction, CloneStatus
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.python_nodes.models import PythonNodeExecutionResult
from sqlbuild.executor.run.models import HookExecutionResult, ModelExecutionResult
from sqlbuild.executor.scenario.models import ScenarioRunResult
from sqlbuild.executor.scheduling.exceptions import FailedResultError
from sqlbuild.executor.scheduling.models import FailureInputs, LifecycleNodeResult
from sqlbuild.executor.scheduling.types import ExecutionStatus, LifecycleNodeStatus
from sqlbuild.executor.testing.models import SqlTestExecutionResult
from sqlbuild.executor.testing.types import SqlTestOutcome
from sqlbuild.runtime.contracts.types import ExecutionResourceKind

_RECORD_FIELDS: frozenset[str] = frozenset(
    {"failure", "error_message", "message", "error_code", "failed_phase", "error_detail"}
)
_PHASE_FIELDS: tuple[str, ...] = ("failed_phase", "phase")
_MESSAGE_FIELDS: tuple[str, ...] = ("error_message", "message")
_CODE_FIELD: str = "error_code"
_DETAIL_FIELD: str = "error_detail"
_LOAD_RESULT_PREFIXES: dict[object, str] = {
    ExecutionResourceKind.LOAD: "load",
    ExecutionResourceKind.SINK: "sink",
}


@dataclass(frozen=True, slots=True)
class _FailedShape:
    """How one result class marks itself failed and names its node."""

    status_field: str
    failed_statuses: tuple[Enum, ...]
    node: Callable[[Mapping[str, Any]], str]
    also_failed: Mapping[str, Enum] = dataclasses.field(default_factory=dict)


_SHAPES: dict[type[Any], _FailedShape] = {
    ModelExecutionResult: _FailedShape(
        "status", (ExecutionStatus.FAILED,), lambda v: f"model:{v['model_name']}"
    ),
    HookExecutionResult: _FailedShape(
        "status",
        (ExecutionStatus.FAILED,),
        lambda v: f"hook:{v['phase']}[{v['index']}]:{v['label']}",
    ),
    SeedExecutionResult: _FailedShape(
        "status", (ExecutionStatus.FAILED,), lambda v: f"seed:{v['seed_name']}"
    ),
    FunctionExecutionResult: _FailedShape(
        "status",
        (ExecutionStatus.FAILED,),
        lambda v: f"{v['function_kind']}:{v['function_name']}",
    ),
    LoadExecutionResult: _FailedShape(
        "status",
        (ExecutionStatus.FAILED,),
        lambda v: (
            f"{_LOAD_RESULT_PREFIXES.get(v.get('resource_kind'), 'source')}:{v['source_name']}"
        ),
    ),
    PythonNodeExecutionResult: _FailedShape(
        "status", (PythonNodeStatus.FAILED,), lambda v: f"{v['kind']}:{v['node_name']}"
    ),
    LifecycleNodeResult: _FailedShape(
        "status", (LifecycleNodeStatus.FAILED,), lambda v: f"{v['kind']}:{v['name']}"
    ),
    SqlTestExecutionResult: _FailedShape(
        "outcome",
        (SqlTestOutcome.ERROR, SqlTestOutcome.FAIL, SqlTestOutcome.TIMEOUT),
        lambda v: f"sql_test:{v['test_name']}",
    ),
    ScenarioRunResult: _FailedShape(
        "status", (ExecutionStatus.FAILED,), lambda v: f"scenario:{v['scenario_name']}"
    ),
    CloneItemResult: _FailedShape(
        "status",
        (CloneStatus.FAILED,),
        lambda v: f"clone:{v['name']}",
        also_failed={"action": CloneAction.FAILED},
    ),
}


def build_failed_result(*, target: Any, inputs: FailureInputs, fields: Mapping[str, Any]) -> Any:
    """`target` (a result class, or a result to copy) built as failed with its failure record."""

    result_type: type[Any] = target if isinstance(target, type) else type(target)
    shape: _FailedShape | None = _SHAPES.get(result_type)
    if shape is None:
        raise FailedResultError(f"failed_result does not build {result_type.__name__}")
    passed: frozenset[str] = _RECORD_FIELDS & fields.keys()
    if passed:
        raise FailedResultError(
            f"failed_result sets {', '.join(sorted(passed))} from the failure record"
        )
    status: object = fields.get(shape.status_field, shape.failed_statuses[0])
    if status not in shape.failed_statuses:
        raise FailedResultError(f"failed_result cannot record {result_type.__name__} as {status}")
    names: set[str] = {result_field.name for result_field in dataclasses.fields(result_type)}
    phase_field: str | None = next((n for n in _PHASE_FIELDS if n in names), None)
    given: dict[str, Any] = {
        **fields,
        **({} if inputs.phase is None or phase_field is None else {phase_field: inputs.phase}),
    }
    values: dict[str, Any] = (
        given
        if isinstance(target, type)
        else {f.name: getattr(target, f.name) for f in dataclasses.fields(target)} | given
    )
    record: FailureRecord = record_failure(
        node=shape.node(values),
        inputs=inputs,
        earlier=None if isinstance(target, type) else target.failure,
    )
    stated: dict[str, object] = {_CODE_FIELD: record.code, _DETAIL_FIELD: record.detail}
    filled: dict[str, Any] = {
        **given,
        **shape.also_failed,
        **{name: value for name, value in stated.items() if value is not None and name in names},
        shape.status_field: status,
        "failure": record,
        next(n for n in _MESSAGE_FIELDS if n in names): record.reason,
    }
    if isinstance(target, type):
        return target(**filled)
    return dataclasses.replace(target, **filled)


def record_failure(
    *, node: str, inputs: FailureInputs, earlier: FailureRecord | None
) -> FailureRecord:
    """The site's record: one it passes through, or a new one keeping what `earlier` knew."""

    if inputs.failure is not None:
        stated: tuple[object, ...] = (
            inputs.reason,
            inputs.error,
            inputs.phase,
            inputs.code,
            inputs.detail,
        )
        if any(value is not None for value in stated):
            raise FailedResultError("failed_result takes either a failure record or what it says")
        return inputs.failure
    phase: Enum | str | None = inputs.phase
    return FailureRecord(
        site=(node, inputs.code_path),
        reason=inputs.reason,
        error=inputs.error,
        facts=(
            (
                str(getattr(phase, "value", phase))
                if phase is not None
                else (None if earlier is None else earlier.phase)
            ),
            inputs.code if inputs.code is not None or earlier is None else earlier.code,
            inputs.detail if inputs.detail is not None or earlier is None else earlier.detail,
        ),
    )
