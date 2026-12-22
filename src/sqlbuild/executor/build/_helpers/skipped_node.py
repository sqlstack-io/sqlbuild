"""What a node the build does not run reports, and how its lifecycle records the skip or refusal."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from typing import Any

from sqlbuild._native import (
    BuildVerdicts,
    CompiledObjectKey,
    CompiledResourceType,
    SinkPlanEntry,
    SkipOrigin,
    SourceEntry,
)
from sqlbuild.executor.build._helpers.indexes import canonical_resource_id
from sqlbuild.executor.build._helpers.load_node import skipped_build_load_result
from sqlbuild.executor.build.constants import BUILD_SINK_MODEL_FAILED_CODE
from sqlbuild.executor.build.models import (
    BuildIndexes,
    FunctionExecutionResult,
    SeedExecutionResult,
)
from sqlbuild.executor.load.main._skipped_result import skipped_load_result
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.run.models import ModelExecutionResult
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.runtime.contracts.types import ExecutionResourceKind
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)


def skipped_node_result(
    *,
    key: CompiledObjectKey,
    indexes: BuildIndexes,
    source_map: Mapping[str, SourceEntry],
    reason: str,
    built: tuple[Sequence[ModelExecutionResult], BuildVerdicts | None, bool] = ((), None, False),
) -> (
    ModelExecutionResult
    | SeedExecutionResult
    | FunctionExecutionResult
    | LoadExecutionResult
    | None
):
    """`key`'s skipped result for `reason`, or None without a plan entry; a sink reads `built`."""

    if key.resource_type == CompiledResourceType.MODEL:
        if (model := indexes.model_entries_by_key.get(key)) is not None:
            return ModelExecutionResult(
                model_name=model.name, status=ExecutionStatus.SKIPPED, skip_reason=reason
            )
    elif key.resource_type == CompiledResourceType.SEED:
        if (seed := indexes.seed_entries_by_key.get(key)) is not None:
            return SeedExecutionResult(
                seed_name=seed.name, status=ExecutionStatus.SKIPPED, skip_reason=reason
            )
    elif key.resource_type in {CompiledResourceType.UDF, CompiledResourceType.TABLE_FN}:
        if (function := indexes.function_entries_by_key.get(key)) is not None:
            return FunctionExecutionResult(
                function_name=function.name,
                status=ExecutionStatus.SKIPPED,
                function_kind=str(key.resource_type),
                skip_reason=reason,
            )
    elif key.resource_type == CompiledResourceType.LOAD:
        if key in indexes.load_entries_by_key:
            return skipped_build_load_result(key=key, reason=reason)
    elif key.resource_type == CompiledResourceType.SOURCE:
        if (load := indexes.source_load_entries_by_key.get(key)) is not None:
            return skipped_load_result(source=source_map[load.name], reason=reason)
    elif key.resource_type == CompiledResourceType.SINK:
        if (sink := indexes.sink_entries_by_key.get(key)) is not None:
            return sink_result(
                entry=sink,
                held=_held(key=key, indexes=indexes, built=built, reason=reason),
                models=built[0],
            )
    return None


def _held(
    *,
    key: CompiledObjectKey,
    indexes: BuildIndexes,
    built: tuple[Sequence[ModelExecutionResult], BuildVerdicts | None, bool],
    reason: str,
) -> tuple[str, bool] | None:
    """Why sink `key` didn't run, and whether a failure caused it; None when it was dispatched."""

    verdicts: BuildVerdicts | None = built[1]
    if verdicts is None or not (built[2] or verdicts.holds(key)):
        return None
    cause: SkipOrigin | None = verdicts.skip_cause(canonical_resource_id(indexes=indexes, key=key))
    return reason, cause is not None and cause.failed


def sink_result(
    *,
    entry: SinkPlanEntry,
    held: tuple[str, bool] | None,
    models: Sequence[ModelExecutionResult] = (),
) -> LoadExecutionResult:
    """`entry`'s skip: its plan reason, else why its model wasn't built, refused when selected."""

    fields: dict[str, Any] = {
        "source_name": entry.name,
        "loader_name": "",
        "target": entry.name,
        "resource_kind": ExecutionResourceKind.SINK,
        "rows_affected": None,
    }
    model: ModelExecutionResult | None = next(
        (result for result in models if result.model_name == entry.model), None
    )
    reason: str | None = entry.reason
    if reason is None:
        reason = _unbuilt_reason(entry=entry, model=model, held=None if held is None else held[0])
        if held is not None and entry.explicit and held[1]:
            return failed_result(
                LoadExecutionResult,
                reason=f"sink {entry.name} was selected, but {reason.removeprefix('skipped: ')}",
                code=BUILD_SINK_MODEL_FAILED_CODE,
                **fields,
            )
    return LoadExecutionResult(status=ExecutionStatus.SKIPPED, skip_reason=reason, **fields)


def _unbuilt_reason(
    *, entry: SinkPlanEntry, model: ModelExecutionResult | None, held: str | None
) -> str:
    """Why the sink has no fresh table: its model's failure or skip, else `held`."""

    if model is None or model.status == ExecutionStatus.SUCCESS:
        return held or f"skipped: {entry.model} wasn't built"
    why: str | None = held
    if model.status == ExecutionStatus.FAILED:
        why = f"failed with {model.error_code}" if model.error_code else "failed"
    elif model.skip_reason:
        why = model.skip_reason
    return f"skipped: {entry.model} wasn't built ({why or model.status.value})"


def record_unrun(
    *, lifecycle: ResourceAttemptLifecycle, result: object, cause: SkipOrigin | None
) -> None:
    """Record a node the scheduler never ran: refused when `result` failed, else skipped."""

    failure: object = getattr(result, "failure", None)
    if failure is not None:
        lifecycle.failed(error_code=getattr(failure, "code", None))
        return
    lifecycle.skipped(
        skip_code="stopped" if getattr(result, "build_stopped", False) else "scheduler",
        skip_mode=getattr(getattr(result, "skip_mode", None), "value", None),
        cause=cause,
    )


def record_skip(
    *,
    lifecycle: ResourceAttemptLifecycle,
    key: CompiledObjectKey,
    result: object,
    cause: SkipOrigin | None,
) -> None:
    """Record `result`'s skip; a load skipped with no upstream skipped itself and has no cause."""

    own: bool = (
        key.resource_type == CompiledResourceType.SOURCE
        and getattr(result, "skipped_because_of", None) is None
    )
    lifecycle.skipped(
        skip_code="explicit" if own else "scheduler",
        skip_mode=getattr(getattr(result, "skip_mode", None), "value", None),
        cause=None if own else cause,
    )
