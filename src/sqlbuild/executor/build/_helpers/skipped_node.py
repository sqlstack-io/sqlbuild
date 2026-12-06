"""What a node the build does not run reports."""

from __future__ import annotations

from collections.abc import Mapping

from sqlbuild._native import (
    CompiledObjectKey,
    CompiledResourceType,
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
