"""Direct build retention execution phases."""

from __future__ import annotations

import logging
from collections.abc import Callable
from typing import Any

from dagnet.engine.main.stops_build import stops_build
from dagnet.runtime.observability.main.canonicalize_operation_adapter import (
    canonicalize_operation_adapter,
)
from dagnet.runtime.observability.models import OperationAttributes

from sqlbuild._native import (
    IncrementalMode,
    ModelPlanEntry,
    PlanAction,
    PlanOutput,
    RetentionDirection,
    RetentionPlanEntry,
    RetentionPlanPhase,
    TableType,
    TableTypePlanEntry,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapter.contract.models import (
    RelationInfo,
    RenderedRetentionChange,
    RetentionRequest,
    RetentionState,
)
from sqlbuild.adapter.contract.types import RetentionChangePhase, RetentionScope
from sqlbuild.adapter.relations.main.resolve_qualified_name_parts import (
    resolve_qualified_name_parts,
)
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.build.constants import BUILD_RETENTION_UNRECONCILED_CODE
from sqlbuild.runtime.observability.classes.operation_lifecycle import (
    OperationLifecycle,
)


def materialization_recreates_relation(entry: ModelPlanEntry) -> bool:
    """Return whether the build always recreates the relation with the planned table type."""

    return (
        entry.action == PlanAction.CREATE_TABLE
        and entry.incremental_mode != IncrementalMode.MICROBATCH
    )


def apply_table_type_conversion(
    *, entry: TableTypePlanEntry, adapter: BaseAdapter, connection: Any
) -> None:
    """Recover by inspection: clean a desired target or recreate and swap an undesired one."""

    destination: str = resolve_qualified_name_parts(
        adapter=adapter,
        database=entry.destination.database,
        schema=entry.destination.schema,
        name=entry.destination.name,
    )
    copy: str = resolve_qualified_name_parts(
        adapter=adapter,
        database=entry.destination.database,
        schema=entry.destination.schema,
        name=entry.copy_name,
    )
    relations: dict[str, RelationInfo] = _inspect_table_type_entry(
        entry=entry, adapter=adapter, connection=connection
    )
    target: RelationInfo | None = relations.get(entry.destination.name.lower())
    if target is None:
        raise ExecutorInputError(
            f"model '{entry.model_name}': table-type conversion target no longer exists"
        )
    desired_transient: bool = entry.desired_type == TableType.TRANSIENT
    if target.is_transient is None:
        raise ExecutorInputError(
            f"model '{entry.model_name}': live table type metadata is unknown; refusing conversion"
        )
    if target.is_transient == desired_transient:
        if entry.copy_name.lower() in relations:
            with OperationLifecycle(
                operation_kind="warehouse",
                operation_name="table_type_conversion",
                attributes=OperationAttributes(
                    phase="convert",
                    adapter=canonicalize_operation_adapter(adapter.adapter_name),
                    target_kind="relation",
                ),
            ) as lifecycle:
                adapter.execute(connection=connection, sql=f"DROP TABLE IF EXISTS {copy}")
                lifecycle.completed(metadata={"changed_count": 1})
        return
    with OperationLifecycle(
        operation_kind="warehouse",
        operation_name="table_type_conversion",
        attributes=OperationAttributes(
            phase="convert",
            adapter=canonicalize_operation_adapter(adapter.adapter_name),
            target_kind="relation",
        ),
    ) as lifecycle:
        if entry.copy_name.lower() in relations:
            adapter.execute(connection=connection, sql=f"DROP TABLE IF EXISTS {copy}")
        if desired_transient:
            adapter.execute(
                connection=connection,
                sql=f"CREATE TRANSIENT TABLE {copy} CLONE {destination} COPY GRANTS",
            )
        else:
            adapter.execute(
                connection=connection,
                sql=f"CREATE TABLE {copy} LIKE {destination} COPY GRANTS",
            )
            adapter.execute(
                connection=connection,
                sql=f"INSERT INTO {copy} SELECT * FROM {destination}",
            )
        copy_info: RelationInfo | None = _inspect_table_type_entry(
            entry=entry, adapter=adapter, connection=connection
        ).get(entry.copy_name.lower())
        if copy_info is None or copy_info.is_transient is None:
            raise ExecutorInputError(
                f"model '{entry.model_name}': conversion copy type metadata is unknown"
            )
        if copy_info.is_transient != desired_transient:
            raise ExecutorInputError(
                f"model '{entry.model_name}': conversion copy was not created with the desired type"
            )
        adapter.execute(connection=connection, sql=f"ALTER TABLE {destination} SWAP WITH {copy}")
        adapter.execute(connection=connection, sql=f"DROP TABLE IF EXISTS {copy}")
        lifecycle.completed(metadata={"changed_count": 1})


def _inspect_table_type_entry(
    *, entry: TableTypePlanEntry, adapter: BaseAdapter, connection: Any
) -> dict[str, RelationInfo]:
    with OperationLifecycle(
        operation_kind="warehouse",
        operation_name="table_type_inspection",
        attributes=OperationAttributes(
            phase="inspect",
            adapter=canonicalize_operation_adapter(adapter.adapter_name),
            target_kind="relation",
        ),
    ) as lifecycle:
        relations: tuple[RelationInfo, ...] = adapter.list_relations(
            connection=connection,
            database=entry.destination.database,
            schemas=(entry.destination.schema,) if entry.destination.schema is not None else None,
            names=(entry.destination.name, entry.copy_name),
        )
        lifecycle.completed(metadata={"item_count": len(relations)})
    return {relation.name.lower(): relation for relation in relations}


def apply_retention_phase(
    *,
    plan: PlanOutput,
    adapter: BaseAdapter,
    connection: Any,
    phase: RetentionPlanPhase,
) -> None:
    """Execute one ordered plan-wide retention phase."""

    entry: RetentionPlanEntry
    for entry in plan.retention_entries:
        if entry.phase == phase:
            _apply_retention_statements(
                adapter=adapter,
                connection=connection,
                statements=entry.statements,
                target_kind=entry.request.scope.value,
            )


def reconcile_model_retention(
    *,
    plan: PlanOutput,
    adapter: BaseAdapter,
    connection: Any,
    model_name: str,
) -> None:
    """Reconcile a successfully materialized relation before item completion."""

    entries: tuple[RetentionPlanEntry, ...] = tuple(
        entry
        for entry in plan.retention_entries
        if model_name in entry.model_names and entry.request.scope == RetentionScope.RELATION
    )
    states: _RetentionStates = _RetentionStates.inspect(
        adapter=adapter, connection=connection, entries=entries
    )
    entry: RetentionPlanEntry
    for entry in entries:
        state: RetentionState = states.current(entry=entry)
        if _state_matches(entry=entry, state=state):
            continue
        changes: tuple[RenderedRetentionChange, ...] = adapter.render_retention_changes(
            request=entry.request, state=state
        )
        change: RenderedRetentionChange
        for change in changes:
            if not _safe_before_build_success(entry=entry, state=state, change=change):
                continue
            states.mark_changed(entry=entry, statements=change.statements)
            _apply_retention_statements(
                adapter=adapter,
                connection=connection,
                statements=change.statements,
                target_kind=entry.request.scope.value,
            )


def reconcile_retention_after_build(
    *, plan: PlanOutput, adapter: BaseAdapter, connection: Any
) -> None:
    """Converge all remaining retention drift after the full build succeeds."""

    recreated_model_names: frozenset[str] = frozenset(
        model_entry.name
        for model_entry in plan.model_entries
        if materialization_recreates_relation(model_entry)
    )
    entries: tuple[RetentionPlanEntry, ...] = tuple(
        entry for entry in plan.retention_entries if entry.phase != RetentionPlanPhase.NONE
    )
    states: _RetentionStates = _RetentionStates.inspect(
        adapter=adapter, connection=connection, entries=entries
    )
    for entry in entries:
        state: RetentionState = states.current(entry=entry)
        if _state_matches(entry=entry, state=state):
            continue
        changes: tuple[RenderedRetentionChange, ...] = adapter.render_retention_changes(
            request=entry.request,
            state=state,
        )
        lowering_permitted: bool = _lowering_permitted(
            entry=entry, state=state, recreated_model_names=recreated_model_names
        )
        for change in changes:
            if not lowering_permitted and change.phase != RetentionChangePhase.PREPARE:
                continue
            states.mark_changed(entry=entry, statements=change.statements)
            _apply_retention_statements(
                adapter=adapter,
                connection=connection,
                statements=change.statements,
                target_kind=entry.request.scope.value,
            )


def _lowering_permitted(
    *, entry: RetentionPlanEntry, state: RetentionState, recreated_model_names: frozenset[str]
) -> bool:
    """Only lower live retention for gated planned decreases or relations created this build."""

    if entry.decreases or entry.direction == RetentionDirection.APPLY_AFTER_CREATE:
        return True
    if entry.model_names and all(name in recreated_model_names for name in entry.model_names):
        return True
    desired_days: int = entry.request.desired_days
    values: tuple[int, ...] = tuple(
        value
        for value in (
            state.delta_log_retention_days,
            state.delta_deleted_file_retention_days,
        )
        if value is not None
    ) or (state.effective_days,)
    return all(value <= desired_days for value in values)


def _safe_before_build_success(
    *, entry: RetentionPlanEntry, state: RetentionState, change: RenderedRetentionChange
) -> bool:
    if change.phase == RetentionChangePhase.FINALIZE:
        return False
    if change.phase == RetentionChangePhase.PREPARE:
        return True
    desired_days: int = entry.request.desired_days
    values: tuple[int, ...] = tuple(
        value
        for value in (
            state.delta_log_retention_days,
            state.delta_deleted_file_retention_days,
        )
        if value is not None
    ) or (state.effective_days,)
    return all(value <= desired_days for value in values)


def _state_matches(*, entry: RetentionPlanEntry, state: RetentionState) -> bool:
    desired_days: int = entry.request.desired_days
    values: tuple[int, ...] = tuple(
        value
        for value in (
            state.delta_log_retention_days,
            state.delta_deleted_file_retention_days,
        )
        if value is not None
    ) or (state.effective_days,)
    return all(value == desired_days for value in values)


class _RetentionStates:
    """Batched retention states, re-inspected per request once this build has changed it."""

    def __init__(
        self,
        *,
        adapter: BaseAdapter,
        connection: Any,
        states: dict[str, RetentionState],
    ) -> None:
        self._adapter: BaseAdapter = adapter
        self._connection: Any = connection
        self._states: dict[str, RetentionState] = states
        self._changed: set[str] = set()

    @classmethod
    def inspect(
        cls,
        *,
        adapter: BaseAdapter,
        connection: Any,
        entries: tuple[RetentionPlanEntry, ...],
    ) -> _RetentionStates:
        return cls(
            adapter=adapter,
            connection=connection,
            states=_inspect_retentions(adapter=adapter, connection=connection, entries=entries),
        )

    def current(self, *, entry: RetentionPlanEntry) -> RetentionState:
        request_id: str = entry.request.request_id
        if request_id in self._changed or request_id not in self._states:
            self._states[request_id] = _inspect_retention(
                adapter=self._adapter, connection=self._connection, entry=entry
            )
            self._changed.discard(request_id)
        return self._states[request_id]

    def mark_changed(self, *, entry: RetentionPlanEntry, statements: tuple[str, ...]) -> None:
        if statements:
            self._changed.add(entry.request.request_id)


def _inspect_retentions(
    *, adapter: BaseAdapter, connection: Any, entries: tuple[RetentionPlanEntry, ...]
) -> dict[str, RetentionState]:
    """Inspect every distinct request in one adapter call per retention scope."""

    requests_by_scope: dict[RetentionScope, dict[str, RetentionRequest]] = {}
    for entry in entries:
        requests_by_scope.setdefault(entry.request.scope, {})[entry.request.request_id] = (
            entry.request
        )
    states: dict[str, RetentionState] = {}
    for scope, requests in requests_by_scope.items():
        with OperationLifecycle(
            operation_kind="warehouse",
            operation_name="retention_inspection",
            attributes=OperationAttributes(
                phase="inspect",
                adapter=canonicalize_operation_adapter(adapter.adapter_name),
                target_kind=scope.value,
            ),
        ) as lifecycle:
            inspected: dict[str, RetentionState] = adapter.inspect_retentions(
                connection=connection, requests=tuple(requests.values())
            )
            lifecycle.completed(
                metadata={
                    "item_count": len(inspected),
                    "changed_count": sum(
                        not _state_matches(entry=entry, state=inspected[entry.request.request_id])
                        for entry in entries
                        if entry.request.request_id in inspected
                    ),
                }
            )
        states.update(inspected)
    return states


def _inspect_retention(
    *, adapter: BaseAdapter, connection: Any, entry: RetentionPlanEntry
) -> RetentionState:
    with OperationLifecycle(
        operation_kind="warehouse",
        operation_name="retention_inspection",
        attributes=OperationAttributes(
            phase="inspect",
            adapter=canonicalize_operation_adapter(adapter.adapter_name),
            target_kind=entry.request.scope.value,
        ),
    ) as lifecycle:
        state: RetentionState = adapter.inspect_retention(
            connection=connection, request=entry.request
        )
        lifecycle.completed(
            metadata={"changed_count": int(not _state_matches(entry=entry, state=state))}
        )
        return state


def _apply_retention_statements(
    *,
    adapter: BaseAdapter,
    connection: Any,
    statements: tuple[str, ...],
    target_kind: str,
) -> None:
    if not statements:
        return
    with OperationLifecycle(
        operation_kind="warehouse",
        operation_name="retention_application",
        attributes=OperationAttributes(
            phase="apply",
            adapter=canonicalize_operation_adapter(adapter.adapter_name),
            target_kind=target_kind,
        ),
    ) as lifecycle:
        statement: str
        for statement in statements:
            adapter.execute(connection=connection, sql=statement)
        lifecycle.completed(metadata={"changed_count": len(statements)})


def reconcile_retention_or_warn(
    *, plan: PlanOutput, adapter: BaseAdapter, connection: Callable[..., Any]
) -> str | None:
    """Converge retention after a successful build, once more on a probed connection; why not."""

    failure: Exception | None = None
    after_error: bool
    for after_error in (False, True):
        try:
            reconcile_retention_after_build(
                plan=plan, adapter=adapter, connection=connection(after_error=after_error)
            )
        except Exception as error:
            if stops_build(error) or isinstance(error, (AdapterUserError, ExecutorInputError)):
                raise
            failure = error
            continue
        return None
    message: str = str(failure).strip() or type(failure).__name__
    logging.getLogger(__name__).warning(
        "%s Retention was not converged after the build: %s",
        BUILD_RETENTION_UNRECONCILED_CODE,
        message,
    )
    return message
