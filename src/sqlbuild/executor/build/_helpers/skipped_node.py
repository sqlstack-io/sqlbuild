"""What a node the build does not run reports, and how its lifecycle records the skip."""

from __future__ import annotations

from collections.abc import Mapping

from sqlbuild._native import (
    CompiledObjectKey,
    CompiledResourceType,
    SkipOrigin,
    SourceEntry,
)
from sqlbuild.executor.build._helpers.load_node import skipped_build_load_result
from sqlbuild.executor.build.models import (
    BuildIndexes,
    FunctionExecutionResult,
    SeedExecutionResult,
)
from sqlbuild.executor.load.main._skipped_result import skipped_load_result
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.run.models import ModelExecutionResult
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)


def skipped_node_result(
    *,
    key: CompiledObjectKey,
    indexes: BuildIndexes,
    source_map: Mapping[str, SourceEntry],
    reason: str,
) -> (
    ModelExecutionResult
    | SeedExecutionResult
    | FunctionExecutionResult
    | LoadExecutionResult
    | None
):
    """The skipped result `key` reports for `reason`, or None when the plan has no entry for it."""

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
    return None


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
