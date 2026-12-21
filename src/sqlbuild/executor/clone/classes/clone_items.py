"""One clone run's items: which views to skip, how each runs, and the results in plan order."""

from __future__ import annotations

from collections.abc import Callable, Sequence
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
from sqlbuild.executor.clone._helpers.scheduling import reads_inputs
from sqlbuild.executor.clone.models import CloneExecutionInput, CloneItemResult
from sqlbuild.executor.clone.types import CloneAction, CloneEntry, CloneStatus
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)


class CloneItems:
    """Gate, run and record each item; `gate` and `finished` run on the scheduling thread only."""

    def __init__(
        self,
        *,
        inputs: CloneExecutionInput,
        entries: Sequence[CloneEntry],
        origins_by_key: dict[
            CompiledObjectKey, CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry
        ],
        relation_lookup: RelationLookup,
        available_keys: set[CompiledObjectKey],
        older_tables: frozenset[str],
    ) -> None:
        self._inputs: CloneExecutionInput = inputs
        self._origins_by_key: dict[
            CompiledObjectKey, CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry
        ] = origins_by_key
        self._relation_lookup: RelationLookup = relation_lookup
        self._available_keys: set[CompiledObjectKey] = available_keys
        self._older_tables: frozenset[str] = older_tables
        self._order: dict[CompiledObjectKey, int] = {
            entry.key: index for index, entry in enumerate(entries)
        }
        self._total: int = len(entries)
        self._stale: dict[CompiledObjectKey, str] = {}
        self._completed: list[tuple[int, CloneItemResult]] = []

    def gate(self, *, entry: CloneEntry) -> CloneItemResult | None:
        """A view's or function's skip when it reads an input older than this version."""

        if not isinstance(entry, ModelPlanEntry | FunctionPlanEntry) or not reads_inputs(entry):
            return None
        origin: CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry | None = (
            self._origins_by_key.get(entry.key)
        )
        skipped: CloneItemResult | None = stale_input_result(
            destination_entry=entry,
            origin_relation=None if origin is None else origin.destination.qualified_name,
            stale_inputs=tuple(
                self._stale[dependency]
                for dependency in self._inputs.upstream_deps.get(entry.key, ())
                if dependency in self._stale
            ),
        )
        if skipped is None:
            return None
        return self._recorded(entry=entry, outcome=lambda: skipped)

    def execute(self, *, entry: CloneEntry, connection: Any) -> CloneItemResult:
        """Clone or recreate one relation on a worker's own connection."""

        available: set[CompiledObjectKey] = set(self._available_keys)
        if self._inputs.on_start is not None:
            self._inputs.on_start(name=entry.name)
        return self._recorded(
            entry=entry,
            outcome=lambda: execute_clone_destination_item(
                destination_entry=entry,
                inputs=replace(self._inputs, destination_connection=connection),
                origins_by_key=self._origins_by_key,
                relation_lookup=self._relation_lookup,
                available_keys=available,
            ),
        )

    def finished(self, *, entry: CloneEntry, item_result: CloneItemResult) -> None:
        """Record a finished item, what later views may read, and report it."""

        self._completed.append((self._order[entry.key], item_result))
        if item_result.status == CloneStatus.SUCCESS:
            self._available_keys.add(entry.key)
        elif item_result.status == CloneStatus.FAILED or isinstance(entry, FunctionPlanEntry):
            self._available_keys.discard(entry.key)
        reason: str | None = self._stale_reason(entry=entry, item_result=item_result)
        if reason is not None:
            self._stale[entry.key] = reason
        if self._inputs.on_item is not None:
            self._inputs.on_item(index=len(self._completed), total=self._total, item=item_result)

    def results(self) -> list[CloneItemResult]:
        """Every finished item's result, in plan order."""

        return [item for _, item in sorted(self._completed, key=lambda pair: pair[0])]

    def _stale_reason(self, *, entry: CloneEntry, item_result: CloneItemResult) -> str | None:
        if item_result.action == CloneAction.SKIPPED_STALE_INPUT:
            return f"{entry.name}, skipped because it reads an older input"
        if (
            item_result.status == CloneStatus.SUCCESS
            and item_result.action in {CloneAction.CLONED, CloneAction.COPIED}
            and entry.name in self._older_tables
            and isinstance(entry, ModelPlanEntry)
        ):
            return f"{entry.name}, cloned from {item_result.origin_relation} at an older definition"
        return None

    def _recorded(
        self, *, entry: CloneEntry, outcome: Callable[[], CloneItemResult]
    ) -> CloneItemResult:
        resource_kind: str = str(entry.key.resource_type)
        with clone_item_enrichment(
            resource_name=entry.name, enabled=self._inputs.on_item is not None
        ):
            with ResourceAttemptLifecycle(
                resource_id=f"{resource_kind}:{entry.name}",
                resource_kind=resource_kind,
                resource_name=entry.name,
                run_id=self._inputs.run_id,
            ) as lifecycle:
                item_result: CloneItemResult = outcome()
                if item_result.status == CloneStatus.FAILED:
                    lifecycle.failed(
                        error_code=None if item_result.failure is None else item_result.failure.code
                    )
        return item_result
