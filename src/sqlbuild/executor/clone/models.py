"""Clone execution models."""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

from sqlbuild._native import (
    CloneSourcePlanEntry,
    CompiledObjectKey,
    CompiledRelationLocation,
    FailureRecord,
    FunctionPlanEntry,
    ModelPlanEntry,
    SeedPlanEntry,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import LifeCycleEvent, RetentionRequest
from sqlbuild.executor.clone.types import (
    CloneAction,
    CloneItemCallback,
    CloneItemStartCallback,
    ClonePhaseCallback,
    CloneStatus,
)


@dataclass(frozen=True)
class CloneSourceEntries:
    """Origin and destination managed source entries for one clone run."""

    origin: tuple[CloneSourcePlanEntry, ...] = field(default_factory=tuple)
    destination: tuple[CloneSourcePlanEntry, ...] = field(default_factory=tuple)


@dataclass(frozen=True)
class CloneExecutionInput:
    """All runtime inputs required to execute one clone plan."""

    source_entries: CloneSourceEntries
    origin_model_entries: tuple[ModelPlanEntry, ...]
    destination_model_entries: tuple[ModelPlanEntry, ...]
    origin_seed_entries: tuple[SeedPlanEntry, ...]
    destination_seed_entries: tuple[SeedPlanEntry, ...]
    destination_function_entries: tuple[FunctionPlanEntry, ...]
    execution_order: tuple[CompiledObjectKey, ...]
    adapter: BaseAdapter
    destination_connection: Any
    hard_copy: bool
    run_id: str
    query_change_tracking: bool
    upstream_deps: dict[CompiledObjectKey, tuple[CompiledObjectKey, ...]] = field(
        default_factory=dict
    )
    dependency_locations: dict[CompiledObjectKey, CompiledRelationLocation] = field(
        default_factory=dict
    )
    destination_retention_requests: dict[str, RetentionRequest] = field(default_factory=dict)
    destination_transient_models: frozenset[str] = frozenset()
    allow_namespace_retention_decrease: bool = False
    on_item: CloneItemCallback | None = None
    on_start: CloneItemStartCallback | None = None
    """Called on the connection that begins an item, before it runs.

    A skip decided without running the item never starts it.
    """
    on_phase: ClonePhaseCallback | None = None
    """Told each preparation step the executor finished, before the items run."""
    concurrency: int = 1
    """The most relations cloned at once; each runs on its own destination connection."""
    skip_stale_inputs: bool = False
    """Skip views over relations the origin built at older code; a deferred clone keeps them."""
    connection_config: dict[str, Any] | None = None
    """The destination's connection settings, opened once per extra worker; none keeps it serial."""


@dataclass(frozen=True)
class CloneItemResult:
    name: str
    action: CloneAction
    status: CloneStatus
    message: str | None = None
    origin_relation: str | None = None
    destination_relation: str | None = None
    duration_seconds: float | None = None
    executed_statements: tuple[LifeCycleEvent, ...] = field(default_factory=tuple)
    failure: FailureRecord | None = field(default=None, compare=False, repr=False)


@dataclass(frozen=True)
class PrephaseProgressRow:
    """One clone prephase progress row."""

    label: str
    name: str
    status: str
    duration_seconds: float | None = None
    caused_by_names: tuple[str, ...] = ()
    detail: str = ""


@dataclass(frozen=True)
class CloneExecutionResult:
    item_results: tuple[CloneItemResult, ...] = field(default_factory=tuple)
