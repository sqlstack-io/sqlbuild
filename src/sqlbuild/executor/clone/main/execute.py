"""Clone execution."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import replace
from typing import Any

from sqlbuild._native import (
    CloneSourcePlanEntry,
    CompiledObjectKey,
    FunctionPlanEntry,
    ModelPlanEntry,
    SeedPlanEntry,
)
from sqlbuild.adapter.contract.models import RelationLookup
from sqlbuild.executor.clone._helpers.canonical_progress import clone_item_enrichment
from sqlbuild.executor.clone._helpers.execution_items import (
    execute_clone_destination_item,
    stale_input_result,
)
from sqlbuild.executor.clone._helpers.fingerprinting import older_origin_tables
from sqlbuild.executor.clone._helpers.inspection import build_clone_relation_lookup
from sqlbuild.executor.clone._helpers.lifecycle import finish_clone, prepare_clone_destination
from sqlbuild.executor.clone._helpers.scheduling import CloneEntry, reads_inputs, run_clone_items
from sqlbuild.executor.clone.models import (
    CloneExecutionInput,
    CloneExecutionResult,
    CloneItemResult,
)
from sqlbuild.executor.clone.types import CloneAction, CloneStatus
from sqlbuild.runtime.observability.classes.operation_lifecycle import OperationLifecycle
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)
from sqlbuild.runtime.observability.main.run_scope import run_scope


def execute_clone(*, inputs: CloneExecutionInput) -> CloneExecutionResult:
    with run_scope(inputs.run_id):
        with OperationLifecycle(
            operation_kind="clone",
            operation_name="clone_execution",
            metadata={"item_count": len(inputs.execution_order)},
        ) as lifecycle:
            result: CloneExecutionResult = _execute_clone(inputs=inputs)
            if any(item.status == CloneStatus.FAILED for item in result.item_results):
                lifecycle.failed(error_code="clone_execution_failed")
            return result


def _execute_clone(*, inputs: CloneExecutionInput) -> CloneExecutionResult:
    origin_models_by_name: dict[str, ModelPlanEntry] = {
        entry.name: entry for entry in inputs.origin_model_entries
    }
    origin_seeds_by_name: dict[str, SeedPlanEntry] = {
        entry.name: entry for entry in inputs.origin_seed_entries
    }
    origin_sources_by_name: dict[str, CloneSourcePlanEntry] = {
        entry.name: entry for entry in inputs.source_entries.origin
    }
    destination_entries: tuple[
        CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry | FunctionPlanEntry, ...
    ] = (
        *inputs.source_entries.destination,
        *inputs.destination_seed_entries,
        *inputs.destination_model_entries,
        *inputs.destination_function_entries,
    )
    _ = prepare_clone_destination(
        inputs=inputs,
        destination_entries=destination_entries,
    )

    destination_entries_by_key: dict[
        CompiledObjectKey, CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry | FunctionPlanEntry
    ] = {entry.key: entry for entry in destination_entries}
    ordered_destination_entries: tuple[
        CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry | FunctionPlanEntry, ...
    ] = tuple(
        destination_entries_by_key[key]
        for key in inputs.execution_order
        if key in destination_entries_by_key
    )
    clonable_entries: tuple[
        tuple[
            CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry,
            CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry,
        ],
        ...,
    ] = tuple(
        (destination_entry, origin_entry)
        for destination_entry in ordered_destination_entries
        if not isinstance(destination_entry, FunctionPlanEntry)
        and (
            origin_entry := (
                origin_sources_by_name.get(destination_entry.name)
                or origin_seeds_by_name.get(destination_entry.name)
                or origin_models_by_name.get(destination_entry.name)
            )
        )
        is not None
    )
    relation_lookup: RelationLookup = build_clone_relation_lookup(
        inputs=inputs, clonable_entries=clonable_entries
    )
    available_keys: set[CompiledObjectKey] = {
        key
        for key, location in inputs.dependency_locations.items()
        if relation_lookup.exists(
            database=location.database,
            schema=location.schema,
            name=location.name,
        )
    }
    origins_by_key: dict[
        CompiledObjectKey, CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry
    ] = {destination.key: origin for destination, origin in clonable_entries}
    older_tables: frozenset[str] = (
        older_origin_tables(
            origin_model_entries=inputs.origin_model_entries,
            destination_model_entries=inputs.destination_model_entries,
            adapter=inputs.adapter,
            connection=inputs.destination_connection,
        )
        if inputs.skip_stale_inputs and inputs.query_change_tracking
        else frozenset()
    )
    stale: dict[CompiledObjectKey, str] = {}
    order: dict[CompiledObjectKey, int] = {
        entry.key: index for index, entry in enumerate(ordered_destination_entries)
    }
    total: int = len(ordered_destination_entries)
    completed: list[tuple[int, CloneItemResult]] = []

    def recorded(
        destination_entry: CloneEntry, outcome: Callable[[], CloneItemResult]
    ) -> CloneItemResult:
        resource_kind: str = str(destination_entry.key.resource_type)
        with clone_item_enrichment(
            resource_name=destination_entry.name, enabled=inputs.on_item is not None
        ):
            with ResourceAttemptLifecycle(
                resource_id=f"{resource_kind}:{destination_entry.name}",
                resource_kind=resource_kind,
                resource_name=destination_entry.name,
                run_id=inputs.run_id,
            ) as lifecycle:
                item_result: CloneItemResult = outcome()
                if item_result.status == CloneStatus.FAILED:
                    lifecycle.failed(error_code="clone_item_failed")
        return item_result

    def gate(destination_entry: CloneEntry) -> CloneItemResult | None:
        if not reads_inputs(destination_entry):
            return None
        skipped: CloneItemResult | None = stale_input_result(
            destination_entry=destination_entry,
            origin_relation=(
                origin.destination.qualified_name
                if (origin := origins_by_key.get(destination_entry.key)) is not None
                else None
            ),
            stale_inputs=tuple(
                stale[dependency]
                for dependency in inputs.upstream_deps.get(destination_entry.key, ())
                if dependency in stale
            ),
        )
        if skipped is None:
            return None
        return recorded(destination_entry, lambda: skipped)

    def execute(destination_entry: CloneEntry, connection: Any) -> CloneItemResult:
        return recorded(
            destination_entry,
            lambda: execute_clone_destination_item(
                destination_entry=destination_entry,
                inputs=replace(inputs, destination_connection=connection),
                origins_by_key=origins_by_key,
                relation_lookup=relation_lookup,
                available_keys=set(available_keys),
            ),
        )

    def finished(destination_entry: CloneEntry, item_result: CloneItemResult) -> None:
        completed.append((order[destination_entry.key], item_result))
        _ = _updated_available_keys(
            available_keys=available_keys,
            destination_entry=destination_entry,
            item_result=item_result,
        )
        if item_result.action == CloneAction.SKIPPED_STALE_INPUT:
            stale[destination_entry.key] = (
                f"{destination_entry.name}, skipped because it reads an older input"
            )
        elif (
            item_result.status == CloneStatus.SUCCESS
            and item_result.action in {CloneAction.CLONED, CloneAction.COPIED}
            and destination_entry.name in older_tables
            and isinstance(destination_entry, ModelPlanEntry)
        ):
            stale[destination_entry.key] = (
                f"{destination_entry.name}, cloned from {item_result.origin_relation} "
                "at an older definition"
            )
        if inputs.on_item is not None:
            inputs.on_item(index=len(completed), total=total, item=item_result)

    run_clone_items(
        entries=ordered_destination_entries,
        inputs=inputs,
        gate=gate,
        execute=execute,
        finished=finished,
    )
    results: list[CloneItemResult] = [
        item for _, item in sorted(completed, key=lambda pair: pair[0])
    ]

    return finish_clone(results=results, inputs=inputs)


def _updated_available_keys(
    *,
    available_keys: set[CompiledObjectKey],
    destination_entry: CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry | FunctionPlanEntry,
    item_result: CloneItemResult,
) -> set[CompiledObjectKey]:
    if item_result.status == CloneStatus.SUCCESS:
        available_keys.add(destination_entry.key)
    elif item_result.status == CloneStatus.FAILED or isinstance(
        destination_entry, FunctionPlanEntry
    ):
        available_keys.discard(destination_entry.key)
    return available_keys
