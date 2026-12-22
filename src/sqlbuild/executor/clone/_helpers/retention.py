"""Destination-only clone retention policy helpers."""

from __future__ import annotations

from typing import Any

from dagnet.runtime.observability.main.canonicalize_operation_adapter import (
    canonicalize_operation_adapter,
)
from dagnet.runtime.observability.models import OperationAttributes

from sqlbuild._native import ResolvedTimeTravelRetention, RetentionPlanPhase
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import (
    RenderedRetentionChange,
    RetentionRequest,
    RetentionState,
)
from sqlbuild.adapter.contract.types import BuiltinAdapter, RetentionScope
from sqlbuild.compiler.compile.types import CompiledProjectView
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.runtime.observability.classes.operation_lifecycle import (
    OperationLifecycle,
)


def build_clone_retention_requests(
    *,
    project: CompiledProjectView,
    adapter_name: str,
    namespace_owned: bool,
    selected_model_names: frozenset[str] | None = None,
) -> dict[str, RetentionRequest]:
    """Build requests exclusively from destination compiled model policies."""

    requests: dict[str, RetentionRequest] = {}
    selected_names: frozenset[str] = (
        frozenset(model.name for model in project.models)
        if selected_model_names is None
        else selected_model_names
    )
    selected_namespace_scopes: frozenset[tuple[str | None, str]] = frozenset(
        (model.destination.database, model.destination.schema)
        for model in project.models
        if model.name in selected_names and model.destination.schema is not None
    )
    namespace_values: dict[tuple[str | None, str], int] = {}
    for model in project.models:
        policy: ResolvedTimeTravelRetention = model.config.time_travel_retention
        if policy.unmanaged or policy.desired_days is None or model.destination.schema is None:
            continue
        if adapter_name == BuiltinAdapter.BIGQUERY:
            scope_key: tuple[str | None, str] = (
                model.destination.database,
                model.destination.schema,
            )
            if scope_key not in selected_namespace_scopes:
                continue
            if not namespace_owned:
                raise ExecutorInputError(
                    "BigQuery clone retention requires destination target "
                    "owns_time_travel_retention_namespace = true"
                )
            previous: int | None = namespace_values.get(scope_key)
            if previous is not None and previous != policy.desired_days:
                raise ExecutorInputError(
                    f"BigQuery destination dataset {scope_key} has conflicting retention values"
                )
            namespace_values[scope_key] = policy.desired_days
            if model.name not in selected_names:
                continue
            requests[model.name] = RetentionRequest(
                request_id=model.name,
                scope=RetentionScope.NAMESPACE,
                database=model.destination.database,
                schema=model.destination.schema,
                desired_days=policy.desired_days,
            )
            continue
        if model.name not in selected_names:
            continue
        requests[model.name] = RetentionRequest(
            request_id=model.name,
            scope=RetentionScope.RELATION,
            database=model.destination.database,
            schema=model.destination.schema,
            name=model.destination.name,
            desired_days=policy.desired_days,
        )
    return requests


def apply_clone_retention(
    *, request: RetentionRequest, adapter: BaseAdapter, connection: Any
) -> tuple[str, ...]:
    """Apply destination retention after clone creation."""

    state: RetentionState = _inspect_clone_retention(
        request=request, adapter=adapter, connection=connection
    )
    if state.is_transient and request.desired_days > 1:
        raise ExecutorInputError(
            "Snowflake transient clone destinations cannot retain time travel for more than 1 day"
        )
    values: tuple[int, ...] = tuple(
        value
        for value in (
            state.delta_log_retention_days,
            state.delta_deleted_file_retention_days,
        )
        if value is not None
    ) or (state.effective_days,)
    if all(value == request.desired_days for value in values):
        return ()
    changes: tuple[RenderedRetentionChange, ...] = adapter.render_retention_changes(
        request=request, state=state
    )
    statements: tuple[str, ...] = _rendered_statements(changes)
    _apply_clone_retention_statements(
        statements=statements,
        request=request,
        adapter=adapter,
        connection=connection,
    )
    return statements


def apply_clone_namespace_retention_phase(
    *,
    requests: dict[str, RetentionRequest],
    adapter: BaseAdapter,
    connection: Any,
    phase: RetentionPlanPhase,
) -> tuple[str, ...]:
    """Apply each destination namespace policy once in its safe clone phase."""

    namespace_requests: dict[tuple[str | None, str], RetentionRequest] = {
        (request.database, request.schema): request
        for request in requests.values()
        if request.scope == RetentionScope.NAMESPACE
    }
    executed: list[str] = []
    for request in namespace_requests.values():
        state: RetentionState = _inspect_clone_retention(
            request=request, adapter=adapter, connection=connection
        )
        should_apply: bool = (
            phase == RetentionPlanPhase.PRE and request.desired_days > state.effective_days
        ) or (phase == RetentionPlanPhase.POST and request.desired_days < state.effective_days)
        if not should_apply:
            continue
        changes: tuple[RenderedRetentionChange, ...] = adapter.render_retention_changes(
            request=request,
            state=state,
        )
        statements: tuple[str, ...] = _rendered_statements(changes)
        _apply_clone_retention_statements(
            statements=statements,
            request=request,
            adapter=adapter,
            connection=connection,
        )
        executed.extend(statements)
    return tuple(executed)


def _inspect_clone_retention(
    *, request: RetentionRequest, adapter: BaseAdapter, connection: Any
) -> RetentionState:
    with OperationLifecycle(
        operation_kind="warehouse",
        operation_name="retention_inspection",
        attributes=OperationAttributes(
            phase="inspect",
            adapter=canonicalize_operation_adapter(adapter.adapter_name),
            target_kind=request.scope.value,
        ),
    ) as lifecycle:
        state: RetentionState = adapter.inspect_retention(connection=connection, request=request)
        values: tuple[int, ...] = tuple(
            value
            for value in (
                state.delta_log_retention_days,
                state.delta_deleted_file_retention_days,
            )
            if value is not None
        ) or (state.effective_days,)
        lifecycle.completed(
            metadata={"changed_count": int(any(value != request.desired_days for value in values))}
        )
        return state


def _apply_clone_retention_statements(
    *,
    statements: tuple[str, ...],
    request: RetentionRequest,
    adapter: BaseAdapter,
    connection: Any,
) -> None:
    if not statements:
        return
    with OperationLifecycle(
        operation_kind="warehouse",
        operation_name="retention_application",
        attributes=OperationAttributes(
            phase="apply",
            adapter=canonicalize_operation_adapter(adapter.adapter_name),
            target_kind=request.scope.value,
        ),
    ) as lifecycle:
        for statement in statements:
            adapter.execute(connection=connection, sql=statement)
        lifecycle.completed(metadata={"changed_count": len(statements)})


def _rendered_statements(changes: tuple[RenderedRetentionChange, ...]) -> tuple[str, ...]:
    statements: list[str] = []
    for change in changes:
        statements.extend(change.statements)
    return tuple(statements)
