"""Per-item clone execution decisions."""

from __future__ import annotations

import time
from dataclasses import replace
from typing import Any

from sqlbuild._native import (
    CloneSourcePlanEntry,
    CompiledObjectKey,
    FunctionPlanEntry,
    MaterializationType,
    ModelPlanEntry,
    SeedPlanEntry,
)
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationLookup, RetentionRequest
from sqlbuild.adapter.contract.types import RetentionScope
from sqlbuild.executor.build.models import FunctionExecutionResult
from sqlbuild.executor.clone._helpers.operations import clone_relation, recreate_view
from sqlbuild.executor.clone._helpers.retention import apply_clone_retention
from sqlbuild.executor.clone.models import CloneExecutionInput, CloneItemResult
from sqlbuild.executor.clone.types import CloneAction, CloneStatus
from sqlbuild.executor.functions.main._execute import execute_function
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.main._node_error_code import node_error_code
from sqlbuild.executor.scheduling.types import ExecutionStatus


def execute_clone_function_item(
    *,
    destination_entry: FunctionPlanEntry,
    inputs: CloneExecutionInput,
    available_keys: set[CompiledObjectKey],
) -> CloneItemResult:
    """Recreate one function and normalize its clone outcome."""

    missing_dependencies: tuple[CompiledObjectKey, ...] = _missing_destination_dependencies(
        key=destination_entry.key,
        inputs=inputs,
        available_keys=available_keys,
    )
    if missing_dependencies:
        return _missing_dependency_result(
            name=destination_entry.name,
            destination_relation=destination_entry.destination.qualified_name,
            missing_dependencies=missing_dependencies,
            inputs=inputs,
        )
    start: float = time.monotonic()
    recorder: StatementRecorder = StatementRecorder()
    function_result: FunctionExecutionResult = execute_function(
        function_entry=destination_entry,
        adapter=inputs.adapter,
        connection=inputs.destination_connection,
        statement_recorder=recorder,
        run_id=inputs.run_id,
        query_change_tracking=inputs.query_change_tracking,
        schema_prepared=True,
    )
    fields: dict[str, Any] = {
        "name": destination_entry.name,
        "destination_relation": destination_entry.destination.qualified_name,
        "duration_seconds": time.monotonic() - start,
        "executed_statements": function_result.lifecycle_events,
    }
    if function_result.status != ExecutionStatus.SUCCESS:
        return failed_result(CloneItemResult, failure=function_result.failure, **fields)
    return CloneItemResult(
        action=CloneAction.RECREATED_FUNCTION,
        status=CloneStatus.SUCCESS,
        message="; ".join(function_result.warning_messages) or None,
        **fields,
    )


def execute_clone_relation_item(
    *,
    destination_entry: CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry,
    origin_entry: CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry,
    inputs: CloneExecutionInput,
    relation_lookup: RelationLookup,
    available_keys: set[CompiledObjectKey],
) -> CloneItemResult:
    """Clone a physical relation or conditionally recreate one view."""

    if (
        not isinstance(destination_entry, ModelPlanEntry)
        or not isinstance(origin_entry, ModelPlanEntry)
        or destination_entry.materialization_type != MaterializationType.VIEW
    ):
        result: CloneItemResult = clone_relation(
            destination_entry=destination_entry,
            origin_entry=origin_entry,
            adapter=inputs.adapter,
            destination_connection=inputs.destination_connection,
            hard_copy=inputs.hard_copy,
            origin_lookup=relation_lookup,
            destination_is_transient=(
                isinstance(destination_entry, ModelPlanEntry)
                and destination_entry.name in inputs.destination_transient_models
            ),
        )
        return _with_destination_retention(result=result, inputs=inputs)
    missing_dependencies: tuple[CompiledObjectKey, ...] = _missing_destination_dependencies(
        key=destination_entry.key,
        inputs=inputs,
        available_keys=available_keys,
    )
    if missing_dependencies:
        return _missing_dependency_result(
            name=destination_entry.name,
            origin_relation=origin_entry.destination.qualified_name,
            destination_relation=destination_entry.destination.qualified_name,
            missing_dependencies=missing_dependencies,
            inputs=inputs,
        )
    return recreate_view(
        destination_entry=destination_entry,
        origin_entry=origin_entry,
        adapter=inputs.adapter,
        destination_connection=inputs.destination_connection,
    )


def execute_clone_destination_item(
    *,
    destination_entry: CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry | FunctionPlanEntry,
    inputs: CloneExecutionInput,
    origins_by_key: dict[CompiledObjectKey, CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry],
    relation_lookup: RelationLookup,
    available_keys: set[CompiledObjectKey],
) -> CloneItemResult:
    """Execute one typed destination entry through its clone implementation."""

    if isinstance(destination_entry, FunctionPlanEntry):
        return execute_clone_function_item(
            destination_entry=destination_entry,
            inputs=inputs,
            available_keys=available_keys,
        )
    return execute_clone_relation_item(
        destination_entry=destination_entry,
        origin_entry=origins_by_key[destination_entry.key],
        inputs=inputs,
        relation_lookup=relation_lookup,
        available_keys=available_keys,
    )


def stale_input_result(
    *,
    destination_entry: ModelPlanEntry | FunctionPlanEntry,
    origin_relation: str | None,
    stale_inputs: tuple[str, ...],
) -> CloneItemResult | None:
    """A view's skip, without running its SQL, when it reads an input older than this version."""

    if not stale_inputs:
        return None
    return CloneItemResult(
        name=destination_entry.name,
        action=CloneAction.SKIPPED_STALE_INPUT,
        status=CloneStatus.WARNING,
        message=(f"skipped: reads {'; '.join(stale_inputs)}; the next build recreates it"),
        origin_relation=origin_relation,
        destination_relation=destination_entry.destination.qualified_name,
    )


def _with_destination_retention(
    *, result: CloneItemResult, inputs: CloneExecutionInput
) -> CloneItemResult:
    request: RetentionRequest | None = inputs.destination_retention_requests.get(result.name)
    if result.status != CloneStatus.SUCCESS or request is None:
        return result
    if request.scope == RetentionScope.NAMESPACE:
        return result
    try:
        statements: tuple[str, ...] = apply_clone_retention(
            request=request,
            adapter=inputs.adapter,
            connection=inputs.destination_connection,
        )
    except Exception as error:
        return failed_result(
            result,
            reason="destination retention reconciliation failed",
            error=error,
            code=node_error_code(error),
        )
    if not statements:
        return result
    return replace(result, message=f"applied destination retention: {'; '.join(statements)}")


def _missing_destination_dependencies(
    *,
    key: CompiledObjectKey,
    inputs: CloneExecutionInput,
    available_keys: set[CompiledObjectKey],
) -> tuple[CompiledObjectKey, ...]:
    return tuple(
        dependency
        for dependency in inputs.upstream_deps.get(key, ())
        if dependency in inputs.dependency_locations and dependency not in available_keys
    )


def _missing_dependency_result(
    *,
    name: str,
    destination_relation: str | None,
    missing_dependencies: tuple[CompiledObjectKey, ...],
    inputs: CloneExecutionInput,
    origin_relation: str | None = None,
) -> CloneItemResult:
    return CloneItemResult(
        name=name,
        action=CloneAction.SKIPPED_MISSING_DEPENDENCY,
        status=CloneStatus.WARNING,
        message="missing destination dependencies: "
        + ", ".join(
            inputs.dependency_locations[dependency].qualified_name
            or inputs.dependency_locations[dependency].name
            for dependency in missing_dependencies
        ),
        origin_relation=origin_relation,
        destination_relation=destination_relation,
    )
