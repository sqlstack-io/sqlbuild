"""Clone execution."""

from __future__ import annotations

import time

from sqlbuild._native import (
    CloneSourcePlanEntry,
    CompiledObjectKey,
    FunctionPlanEntry,
    ModelPlanEntry,
    SeedPlanEntry,
)
from sqlbuild.adapter.contract.models import RelationLookup
from sqlbuild.executor.clone._helpers.fingerprinting import older_origin_tables
from sqlbuild.executor.clone._helpers.inspection import build_clone_relation_lookup
from sqlbuild.executor.clone._helpers.lifecycle import finish_clone, prepare_clone_destination
from sqlbuild.executor.clone._helpers.scheduling import run_clone_items
from sqlbuild.executor.clone.classes.clone_items import CloneItems
from sqlbuild.executor.clone.models import (
    CloneExecutionInput,
    CloneExecutionResult,
    CloneItemResult,
)
from sqlbuild.executor.clone.types import CloneStatus
from sqlbuild.runtime.observability.classes.operation_lifecycle import OperationLifecycle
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
    preparing: float = time.monotonic()
    _ = prepare_clone_destination(
        inputs=inputs,
        destination_entries=destination_entries,
    )
    _ = _report_phase(
        inputs=inputs,
        phase="prepared_destination",
        started=preparing,
        count=len(destination_entries),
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
    inspecting: float = time.monotonic()
    relation_lookup: RelationLookup = build_clone_relation_lookup(
        inputs=inputs, clonable_entries=clonable_entries
    )
    _ = _report_phase(
        inputs=inputs,
        phase="inspected",
        started=inspecting,
        count=len(clonable_entries) + len(inputs.dependency_locations),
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
    older_tables: frozenset[str] = frozenset()
    if inputs.skip_stale_inputs and inputs.query_change_tracking:
        comparing: float = time.monotonic()
        older_tables = older_origin_tables(
            origin_model_entries=inputs.origin_model_entries,
            destination_model_entries=inputs.destination_model_entries,
            adapter=inputs.adapter,
            connection=inputs.destination_connection,
        )
        _ = _report_phase(
            inputs=inputs,
            phase="compared_origins",
            started=comparing,
            count=len(inputs.origin_model_entries),
        )
    results: list[CloneItemResult] = run_clone_items(
        entries=ordered_destination_entries,
        inputs=inputs,
        items=CloneItems(
            inputs=inputs,
            entries=ordered_destination_entries,
            origins_by_key=origins_by_key,
            relation_lookup=relation_lookup,
            available_keys=available_keys,
            older_tables=older_tables,
        ),
    )
    return finish_clone(results=results, inputs=inputs)


def _report_phase(*, inputs: CloneExecutionInput, phase: str, started: float, count: int) -> None:
    """Tell `inputs.on_phase` that `phase`, begun at monotonic `started`, finished."""

    if inputs.on_phase is not None:
        inputs.on_phase(phase=phase, seconds=time.monotonic() - started, count=count)
