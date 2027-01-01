"""Incremental model execution lifecycle."""

from __future__ import annotations

import re
from contextlib import suppress
from dataclasses import dataclass, replace
from typing import Any

from dagnet.diagnostics.main.diagnostics_context import diagnostics_context
from dagnet.runtime.observability.main.canonicalize_operation_adapter import (
    canonicalize_operation_adapter,
)
from dagnet.runtime.observability.models import OperationAttributes

from sqlbuild._native import (
    DELTA_RELATION_SUFFIX,
    OPERATION_STRATEGIES,
    CursorBounds,
    CursorType,
    IncrementalMode,
    IncrementalStrategy,
    ModelPlanEntry,
    OnSchemaChange,
    TableType,
    error_code,
    error_help,
    fit_auxiliary_relation_name,
    future_cursor_cap_warning,
    maximum_start_cap_warning,
)
from sqlbuild._native import cursor_parse as parse
from sqlbuild._native import cursor_render as render
from sqlbuild._native import cursor_sentinel_from_token as sentinel_from_token
from sqlbuild._native import cursor_sentinel_to_token as sentinel_to_token
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.main.column_name_key import column_name_key
from sqlbuild.adapter.contract.models import ColumnInfo, ReplacementKey
from sqlbuild.adapter.contract.types import CursorKind
from sqlbuild.adapter.relations.main.cached_relation_exists import cached_relation_exists
from sqlbuild.adapter.relations.main.invalidate_cached_relations import invalidate_cached_relations
from sqlbuild.adapter.relations.main.resolve_qualified_name_parts import (
    resolve_qualified_name_parts,
)
from sqlbuild.adapter.relations.main.resolve_relation_location_qualified_name import (
    resolve_relation_location_qualified_name,
)
from sqlbuild.adapter.type_system.constants import MAX_DECIMAL_PRECISION
from sqlbuild.adapter.type_system.main.decimal_union import decimal_union
from sqlbuild.adapter.type_system.main.text_cast_truncates import text_cast_truncates
from sqlbuild.adapter.type_system.main.text_insert_checks_length import (
    text_insert_checks_length,
)
from sqlbuild.adapter.type_system.main.text_retyped import text_retyped
from sqlbuild.adapter.type_system.main.type_holds import type_holds
from sqlbuild.cursor_algebra.types import BoundSentinel
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.auditing.main._audit_failure_message import audit_failure_message
from sqlbuild.executor.auditing.models import AuditExecutionResult
from sqlbuild.executor.run._helpers.execution.final_audits import (
    run_delta_scope_audits,
    run_final_scope_audits,
)
from sqlbuild.executor.run._helpers.execution.hook_phases import (
    run_post_hook_phase,
    run_pre_hook_phase,
)
from sqlbuild.executor.run._helpers.execution.promotion import promote_relation_to_destination
from sqlbuild.executor.run._helpers.execution.results import (
    build_failed_result,
    build_skipped_result,
    write_fingerprint_or_failure,
)
from sqlbuild.executor.run._helpers.execution.schema import inspect_runtime_relation_schema
from sqlbuild.executor.run._helpers.execution.staging import create_intermediate_table
from sqlbuild.executor.run._helpers.execution.table_config import (
    model_output_config,
    model_table_config,
)
from sqlbuild.executor.run._helpers.execution.table_targets import resolve_table_targets
from sqlbuild.executor.run._helpers.materializations.comments import write_model_comments
from sqlbuild.executor.run._helpers.materializations.declared_keys import (
    apply_model_declared_keys,
    withdraw_model_declared_keys,
)
from sqlbuild.executor.run._helpers.validation.altered_text import (
    refuse_altered_text,
    target_text_collations,
)
from sqlbuild.executor.run._helpers.validation.contracts import validate_runtime_contract
from sqlbuild.executor.run._helpers.validation.cursor_bounds import (
    build_runtime_cursor_spec,
    cursor_text,
    cursor_window_unavailable_error,
    has_authoritative_cursor_override,
    has_runtime_owned_cursor_watermarks,
    parse_text_cursor,
    resolve_runtime_cursor_bounds,
    substitute_cursor_sentinels,
)
from sqlbuild.executor.run._helpers.validation.declared_nullability import (
    match_target_nullability,
    not_null_names,
    refuse_declared_nulls,
)
from sqlbuild.executor.run._helpers.validation.repeated_keys import (
    first_build_repeated_keys,
    keyed_write,
    newest_rows,
    refuse_repeated_keys,
)
from sqlbuild.executor.run._helpers.validation.type_enforcement import (
    adopted_stored_columns,
    enforce_types_staged,
    stored_declared_columns,
)
from sqlbuild.executor.run.constants import (
    NOTHING_WRITTEN,
    RUN_NULL_MERGE_KEY_CODE,
    RUN_ROWS_OUTSIDE_WINDOW_CODE,
    RUN_SCHEMA_CHANGE_FAILED_CODE,
    RUN_STAGING_FAILED_CODE,
    STAGING_KEPT,
)
from sqlbuild.executor.run.exceptions import EmptyCursorInputsError
from sqlbuild.executor.run.models import (
    BoundViewGuard,
    FinalAuditRun,
    HookExecutionResult,
    ModelExecutionResult,
    ModelMaterializationContext,
    PostHookPhaseOutcome,
    TableLifecycleState,
    TableTargets,
)
from sqlbuild.executor.run.types import ExecutionPhase
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.runtime.observability.classes.operation_lifecycle import (
    OperationLifecycle,
)

_DEFAULT_ON_SCHEMA_CHANGE: OnSchemaChange = OnSchemaChange.APPEND_NEW_COLUMNS
_INSERTING_POLICIES: frozenset[OnSchemaChange] = frozenset(
    {OnSchemaChange.APPEND_NEW_COLUMNS, OnSchemaChange.IGNORE}
)
_STORED_DECIMAL: re.Pattern[str] = re.compile(r"decimal\s*\(\s*\d+\s*,\s*\d+\s*\)", re.IGNORECASE)
_NULLABLE_TYPE: re.Pattern[str] = re.compile(r"\s*nullable\s*\(", re.IGNORECASE)
_SCHEMA_CHANGING_POLICIES: frozenset[OnSchemaChange] = frozenset(
    {OnSchemaChange.APPEND_NEW_COLUMNS, OnSchemaChange.SYNC_ALL_COLUMNS}
)


@dataclass(frozen=True)
class _DeltaPreparation:
    """Resolved SQL and runtime cursor bounds after delta relation staging."""

    resolved_sql: str
    runtime_cursor_bounds: CursorBounds | None


@dataclass(frozen=True)
class _IncrementalTarget:
    """Physical destination of one incremental model."""

    database: str | None
    schema: str | None
    table: str
    qualified: str


@dataclass(frozen=True)
class _DeltaTypeInputs:
    """Physical delta and target schema inputs for pre-DML type preparation."""

    target_qualified: str
    delta_qualified: str
    target_database: str | None
    target_schema: str | None
    delta_table: str
    target_columns: tuple[ColumnInfo, ...]
    delta_columns: tuple[ColumnInfo, ...]
    declared_columns: tuple[ColumnInfo, ...]


def execute_incremental_entry(
    *,
    context: ModelMaterializationContext,
    declared_columns: tuple[ColumnInfo, ...],
) -> ModelExecutionResult:
    """Execute one incremental model through its delta/DML lifecycle."""

    entry: ModelPlanEntry = context.entry
    adapter: BaseAdapter = context.adapter
    connection: Any = context.connection
    target_database: str | None = entry.destination.database
    target_schema: str | None = entry.destination.schema
    target_table: str = entry.destination.name
    target_qualified: str = resolve_relation_location_qualified_name(
        adapter=adapter, location=entry.destination
    )
    delta_table: str = fit_auxiliary_relation_name(
        base_name=target_table,
        suffix=DELTA_RELATION_SUFFIX,
        identifier_limit=adapter.maximum_identifier_length(),
    )
    delta_qualified: str = resolve_qualified_name_parts(
        adapter=adapter,
        database=target_database,
        schema=target_schema,
        name=delta_table,
    )
    audit_results: list[AuditExecutionResult] = []
    hook_results: list[HookExecutionResult] = []
    statement_recorder: StatementRecorder = StatementRecorder()

    prepared: _DeltaPreparation | ModelExecutionResult = _prepare_cursor_window(
        context=context,
        targets=_IncrementalTarget(
            database=target_database,
            schema=target_schema,
            table=target_table,
            qualified=target_qualified,
        ),
        statement_recorder=statement_recorder,
    )
    if isinstance(prepared, ModelExecutionResult):
        return prepared
    preparation: _DeltaPreparation = prepared
    context = _context_with_runtime_cursor(context=context, preparation=preparation)
    entry = context.entry
    warnings: list[str] = _cursor_safety_warnings(entry.cursor_bounds)

    pre_hook_exit: ModelExecutionResult | None = run_pre_hook_phase(
        context=context,
        warnings=warnings,
        audit_results=audit_results,
        hook_results=hook_results,
        statement_recorder=statement_recorder,
    )
    if pre_hook_exit is not None:
        return pre_hook_exit

    try:
        _stage_delta(
            context=context,
            target_database=target_database,
            target_schema=target_schema,
            delta_qualified=delta_qualified,
            preparation=preparation,
            statement_recorder=statement_recorder,
        )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.STAGING,
            error=exc,
            staging_relation=delta_qualified,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
        )

    try:
        with diagnostics_context(
            sqlbuild_phase="type_enforcement", sqlbuild_action_name="rebuild_delta"
        ):
            initial_delta_columns: tuple[ColumnInfo, ...] = inspect_runtime_relation_schema(
                adapter=adapter,
                connection=connection,
                database=target_database,
                schema=target_schema,
                name=delta_table,
            )
            target_columns: tuple[ColumnInfo, ...] = adapter.widen_target_nullability(
                connection=connection,
                destination=target_qualified,
                target_columns=inspect_runtime_relation_schema(
                    adapter=adapter,
                    connection=connection,
                    database=target_database,
                    schema=target_schema,
                    name=target_table,
                ),
                incoming_columns=_widenable_columns(
                    on_schema_change=entry.on_schema_change or _DEFAULT_ON_SCHEMA_CHANGE,
                    incoming_columns=tuple(
                        column
                        for column in initial_delta_columns
                        if column_name_key(column.name) not in not_null_names(entry)
                    ),
                ),
                statement_recorder=statement_recorder,
            )
            delta_columns, type_warnings = _prepare_incremental_delta_types(
                adapter=adapter,
                connection=connection,
                entry=entry,
                inputs=_DeltaTypeInputs(
                    target_qualified=target_qualified,
                    delta_qualified=delta_qualified,
                    target_database=target_database,
                    target_schema=target_schema,
                    delta_table=delta_table,
                    target_columns=target_columns,
                    delta_columns=initial_delta_columns,
                    declared_columns=declared_columns,
                ),
                statement_recorder=statement_recorder,
            )
            warnings.extend(type_warnings)
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.TYPE_ENFORCEMENT,
            error=exc,
            staging_relation=delta_qualified,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
        )

    try:
        with diagnostics_context(sqlbuild_phase="schema_change", sqlbuild_action_name="inspect"):
            refuse_inserted_text_changes(
                adapter=adapter,
                connection=connection,
                on_schema_change=entry.on_schema_change or _DEFAULT_ON_SCHEMA_CHANGE,
                target_columns=target_columns,
                delta_columns=delta_columns,
                target_qualified=target_qualified,
                delta_qualified=delta_qualified,
            )
            warnings.extend(
                _apply_schema_change(
                    context=context,
                    adapter=adapter,
                    connection=connection,
                    target_qualified=target_qualified,
                    target_columns=target_columns,
                    delta_columns=delta_columns,
                    on_schema_change=entry.on_schema_change or _DEFAULT_ON_SCHEMA_CHANGE,
                    statement_recorder=statement_recorder,
                    declared_columns=declared_columns,
                    bound_views=context.bound_views,
                )
            )
            target_columns = inspect_runtime_relation_schema(
                adapter=adapter,
                connection=connection,
                database=target_database,
                schema=target_schema,
                name=target_table,
            )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.SCHEMA_CHANGE,
            error=exc,
            staging_relation=delta_qualified,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
        )

    try:
        with diagnostics_context(sqlbuild_phase="contract", sqlbuild_action_name="validate_delta"):
            delta_columns: tuple[ColumnInfo, ...] = inspect_runtime_relation_schema(
                adapter=adapter,
                connection=connection,
                database=target_database,
                schema=target_schema,
                name=delta_table,
            )
            validate_runtime_contract(
                entry=entry,
                actual_columns=delta_columns,
                dialect=adapter.sql_analysis_dialect_name,
                bare_text_type=adapter.stored_bare_text_type,
            )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.CONTRACT,
            error=exc,
            staging_relation=delta_qualified,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
        )

    delta_audit_run: FinalAuditRun = run_delta_scope_audits(
        context=context, delta_qualified=delta_qualified
    )
    audit_results.extend(delta_audit_run.results)

    if delta_audit_run.has_error:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.AUDIT,
            error=audit_failure_message(
                audit_results=delta_audit_run.results, consequence="target not updated"
            ),
            staging_relation=delta_qualified,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
        )

    effective_bounds: CursorBounds | None = preparation.runtime_cursor_bounds or entry.cursor_bounds
    cursor_start, cursor_end = _window_tokens(effective_bounds)

    try:
        with diagnostics_context(sqlbuild_phase="dml", sqlbuild_action_name="apply"):
            skipped: str | None = _apply_delta(
                context=context,
                relations=(delta_qualified, target_qualified),
                columns=(delta_columns, target_columns),
                cursor_window=(cursor_start, cursor_end),
                statement_recorder=statement_recorder,
            )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.DML,
            error=exc,
            staging_relation=delta_qualified,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
        )

    final_audit_run: FinalAuditRun = run_final_scope_audits(context=context)
    audit_results.extend(final_audit_run.results)

    if final_audit_run.has_error:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.AUDIT,
            error=audit_failure_message(
                audit_results=final_audit_run.results, consequence="target already updated"
            ),
            staging_relation=delta_qualified,
            promoted_relation=target_qualified,
            warnings=[
                *warnings,
                *withdraw_model_declared_keys(
                    context=context,
                    relation=target_qualified,
                    statement_recorder=statement_recorder,
                ),
            ],
            audit_results=audit_results,
            statement_recorder=statement_recorder,
        )

    warnings.extend(
        apply_model_declared_keys(
            context=context,
            relation=target_qualified,
            audited_before_visible=False,
            statement_recorder=statement_recorder,
        )
    )
    post_hook_outcome: PostHookPhaseOutcome = run_post_hook_phase(
        context=context,
        warnings=warnings,
        audit_results=audit_results,
        hook_results=hook_results,
        statement_recorder=statement_recorder,
        staging_relation=delta_qualified,
        promoted_relation=target_qualified,
    )
    if post_hook_outcome.failure is not None:
        return post_hook_outcome.failure
    if post_hook_outcome.skipped:
        _drop_delta(
            adapter=adapter,
            connection=connection,
            delta_qualified=delta_qualified,
            statement_recorder=statement_recorder,
        )
        return build_skipped_result(
            entry=entry,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
            promoted_relation=target_qualified,
        )

    fingerprint_warnings: tuple[str, ...] | ModelExecutionResult = write_fingerprint_or_failure(
        context=context,
        promoted_relation=target_qualified,
        warnings=warnings,
        audit_results=audit_results,
        statement_recorder=statement_recorder,
        hook_results=hook_results,
        cleanup=lambda: _drop_delta(
            adapter=adapter,
            connection=connection,
            delta_qualified=delta_qualified,
            statement_recorder=statement_recorder,
        ),
    )
    if isinstance(fingerprint_warnings, ModelExecutionResult):
        return fingerprint_warnings

    return ModelExecutionResult(
        model_name=entry.name,
        status=ExecutionStatus.SUCCESS,
        promoted_relation=target_qualified,
        cursor_range_start=cursor_start,
        cursor_range_end=cursor_end,
        cursor_type=entry.cursor_type,
        cursor_grain=entry.cursor_grain,
        future_cursor_safety=(
            effective_bounds.future_safety if effective_bounds is not None else None
        ),
        maximum_start_safety=(
            effective_bounds.maximum_start_safety if effective_bounds is not None else None
        ),
        audit_results=tuple(audit_results),
        warning_messages=tuple(warnings) + fingerprint_warnings,
        notes=() if skipped is None else (skipped,),
        lifecycle_events=statement_recorder.snapshot(),
        hook_results=tuple(hook_results),
    )


def _no_input_rows_result(
    *,
    context: ModelMaterializationContext,
    targets: _IncrementalTarget,
    input_names: tuple[str, ...],
    waiting_on_empty_inputs: bool,
    statement_recorder: StatementRecorder,
) -> ModelExecutionResult:
    """Leave the destination unchanged when the cursor inputs have no rows, then audit it."""

    entry: ModelPlanEntry = context.entry
    final_audit_run: FinalAuditRun = run_final_scope_audits(context=context)
    if final_audit_run.has_error:
        return replace(
            build_failed_result(
                entry=entry,
                phase=ExecutionPhase.AUDIT,
                error=audit_failure_message(
                    audit_results=final_audit_run.results, consequence="target left unchanged"
                ),
                promoted_relation=targets.qualified,
                warnings=[],
                audit_results=list(final_audit_run.results),
                statement_recorder=statement_recorder,
            ),
            empty_cursor_inputs=input_names,
            waiting_on_empty_inputs=waiting_on_empty_inputs,
        )
    recorded: tuple[str, ...] | ModelExecutionResult = write_fingerprint_or_failure(
        context=context,
        promoted_relation=targets.qualified,
        warnings=[],
        audit_results=list(final_audit_run.results),
        statement_recorder=statement_recorder,
        hook_results=[],
        audit_gate_only=True,
    )
    if isinstance(recorded, ModelExecutionResult):
        return replace(
            recorded,
            empty_cursor_inputs=input_names,
            waiting_on_empty_inputs=waiting_on_empty_inputs,
        )
    return ModelExecutionResult(
        model_name=entry.name,
        status=ExecutionStatus.SUCCESS,
        promoted_relation=targets.qualified,
        cursor_type=entry.cursor_type,
        cursor_grain=entry.cursor_grain,
        empty_cursor_inputs=input_names,
        waiting_on_empty_inputs=waiting_on_empty_inputs,
        audit_results=final_audit_run.results,
        warning_messages=recorded,
        lifecycle_events=statement_recorder.snapshot(),
    )


def _stage_delta(
    *,
    context: ModelMaterializationContext,
    target_database: str | None,
    target_schema: str | None,
    delta_qualified: str,
    preparation: _DeltaPreparation,
    statement_recorder: StatementRecorder,
) -> None:
    """Build the delta relation, then refuse null merge keys and repeated keys in it."""

    _prepare_delta_relation(
        context=context,
        target_database=target_database,
        target_schema=target_schema,
        delta_qualified=delta_qualified,
        preparation=preparation,
        statement_recorder=statement_recorder,
    )
    refuse_null_merge_keys(context=context, delta_qualified=delta_qualified, unit="replay")
    refuse_repeated_keys(context=context, relation=delta_qualified, unit="replay")


def _prepare_delta_relation(
    *,
    context: ModelMaterializationContext,
    target_database: str | None,
    target_schema: str | None,
    delta_qualified: str,
    preparation: _DeltaPreparation,
    statement_recorder: StatementRecorder,
) -> None:
    """Create the delta relation after cursor safety has resolved."""

    adapter: BaseAdapter = context.adapter
    connection: Any = context.connection
    if not context.schema_prepared:
        adapter.ensure_schema(
            connection=connection,
            database=target_database,
            schema=target_schema,
            statement_recorder=statement_recorder,
        )
    with diagnostics_context(sqlbuild_phase="materialize", sqlbuild_action_name="create_delta"):
        with OperationLifecycle(
            operation_kind="warehouse",
            operation_name="staging_creation",
            attributes=OperationAttributes(
                phase="create",
                adapter=canonicalize_operation_adapter(adapter.adapter_name),
                target_kind="staging_relation",
            ),
        ) as lifecycle:
            create_intermediate_table(
                adapter=adapter,
                connection=connection,
                destination=delta_qualified,
                sql=preparation.resolved_sql,
                config=model_output_config(context.entry),
                statement_recorder=statement_recorder,
            )
            lifecycle.completed(metadata={"changed_count": 1})


def _resolve_incremental_cursor_bounds(
    *,
    context: ModelMaterializationContext,
    target_database: str | None,
    target_schema: str | None,
    target_table: str,
    target_qualified: str,
) -> _DeltaPreparation:
    """Resolve runtime cursor policy before pre-hook execution."""

    entry: ModelPlanEntry = context.entry
    if not has_runtime_owned_cursor_watermarks(
        entry.cursor_input_relations
    ) or has_authoritative_cursor_override(entry=entry):
        return _DeltaPreparation(resolved_sql=entry.resolved_sql, runtime_cursor_bounds=None)
    if entry.cursor_column is None:
        raise ExecutorInputError("runtime-owned cursor resolution requires cursor_column")
    runtime_cursor_bounds: CursorBounds | None = resolve_runtime_cursor_bounds(
        adapter=context.adapter,
        connection=context.connection,
        target_relation=target_qualified,
        target_database=target_database,
        target_schema=target_schema,
        target_name=target_table,
        spec=build_runtime_cursor_spec(entry=entry),
        watermark_resolver=context.watermark_resolver,
    )
    if runtime_cursor_bounds is None:
        raise cursor_window_unavailable_error(entry=entry)
    return _DeltaPreparation(
        resolved_sql=substitute_cursor_sentinels(
            cursor_format=entry.cursor_format,
            sql=entry.resolved_sql,
            bounds=runtime_cursor_bounds,
            adapter=context.adapter,
            cursor_type=entry.cursor_type,
        ),
        runtime_cursor_bounds=runtime_cursor_bounds,
    )


def _prepare_cursor_window(
    *,
    context: ModelMaterializationContext,
    targets: _IncrementalTarget,
    statement_recorder: StatementRecorder,
) -> _DeltaPreparation | ModelExecutionResult:
    """Settle the cursor window before hooks or staging, or return the run's final result."""

    entry: ModelPlanEntry = context.entry
    if entry.empty_cursor_inputs:
        return _no_input_rows_result(
            context=context,
            targets=targets,
            input_names=entry.empty_cursor_inputs,
            waiting_on_empty_inputs=entry.waiting_on_empty_inputs,
            statement_recorder=statement_recorder,
        )
    try:
        preparation: _DeltaPreparation = _resolve_incremental_cursor_bounds(
            context=context,
            target_database=targets.database,
            target_schema=targets.schema,
            target_table=targets.table,
            target_qualified=targets.qualified,
        )
        if _lacks_required_cursor_window(
            entry=_context_with_runtime_cursor(context=context, preparation=preparation).entry
        ):
            raise cursor_window_unavailable_error(entry=entry)
    except EmptyCursorInputsError as exc:
        return _no_input_rows_result(
            context=context,
            targets=targets,
            input_names=exc.input_names,
            waiting_on_empty_inputs=exc.waiting_on_empty_inputs,
            statement_recorder=statement_recorder,
        )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.STAGING,
            error=exc,
            warnings=[],
            audit_results=[],
            statement_recorder=statement_recorder,
            hook_results=[],
        )
    return preparation


def _lacks_required_cursor_window(*, entry: ModelPlanEntry) -> bool:
    """Return whether a cursor delete would have no window, before any staging work."""

    return (
        entry.incremental_strategy == IncrementalStrategy.DELETE_INSERT
        and entry.cursor_column is not None
        and entry.cursor_bounds is None
    )


def _context_with_runtime_cursor(
    *, context: ModelMaterializationContext, preparation: _DeltaPreparation
) -> ModelMaterializationContext:
    if preparation.runtime_cursor_bounds is None:
        return context
    return replace(
        context,
        entry=replace(context.entry, cursor_bounds=preparation.runtime_cursor_bounds),
    )


def _cursor_safety_warnings(bounds: CursorBounds | None) -> list[str]:
    return [
        warning
        for warning in (future_cursor_cap_warning(bounds), maximum_start_cap_warning(bounds))
        if warning is not None
    ]


def _prepare_incremental_delta_types(
    *,
    adapter: BaseAdapter,
    connection: Any,
    entry: ModelPlanEntry,
    inputs: _DeltaTypeInputs,
    statement_recorder: StatementRecorder,
) -> tuple[tuple[ColumnInfo, ...], tuple[str, ...]]:
    """Apply declared types and preserve undeclared target types before schema comparison."""

    authoritative_columns: tuple[ColumnInfo, ...] = (
        stored_declared_columns(
            adapter=adapter,
            declared_columns=inputs.declared_columns,
            stored_columns=inputs.target_columns,
        )
        if entry.type_enforcement
        else ()
    )
    authoritative_names: frozenset[str] = frozenset(
        column_name_key(column.name) for column in authoritative_columns
    )
    delta_map: dict[str, ColumnInfo] = {
        column_name_key(column.name): column for column in inputs.delta_columns
    }
    effective_policy: OnSchemaChange = entry.on_schema_change or _DEFAULT_ON_SCHEMA_CHANGE
    declared_names: frozenset[str] = frozenset(
        column_name_key(column.name) for column in entry.contract_columns
    )
    preserved_columns: list[tuple[ColumnInfo, ColumnInfo]] = []
    desired_columns: list[ColumnInfo] = list(authoritative_columns)
    if effective_policy in (OnSchemaChange.APPEND_NEW_COLUMNS, OnSchemaChange.IGNORE):
        target_column: ColumnInfo
        for target_column in inputs.target_columns:
            incoming_column: ColumnInfo | None = delta_map.get(column_name_key(target_column.name))
            if (
                incoming_column is not None
                and column_name_key(target_column.name) not in authoritative_names
                and not type_holds(
                    target_type=target_column.type,
                    delta_type=incoming_column.type,
                    dialect=adapter.sql_analysis_dialect_name,
                )
                and not text_cast_truncates(
                    target_type=target_column.type,
                    delta_type=incoming_column.type,
                    dialect=adapter.sql_analysis_dialect_name,
                )
                and _decimal_widening(
                    adapter=adapter,
                    model_name=entry.name,
                    stored=target_column,
                    incoming=incoming_column,
                )
                in (None, target_column)
                and not (
                    column_name_key(target_column.name) in declared_names
                    and adapter.types_equal_apart_from_nullability(
                        left=target_column.type, right=incoming_column.type
                    )
                )
            ):
                desired_columns.append(target_column)
                preserved_columns.append((incoming_column, target_column))

    if desired_columns:
        enforce_types_staged(
            adapter=adapter,
            connection=connection,
            staging_qualified=inputs.delta_qualified,
            staging_database=inputs.target_database,
            staging_schema=inputs.target_schema,
            staging_table=inputs.delta_table,
            declared_columns=tuple(desired_columns),
            table_config={"table_type": TableType.TRANSIENT},
            statement_recorder=statement_recorder,
            adopted_columns=adopted_stored_columns(
                adapter=adapter,
                declared_columns=inputs.declared_columns if entry.type_enforcement else (),
                stored_columns=inputs.target_columns,
            ),
        )

    refuse_declared_nulls(
        adapter=adapter, connection=connection, entry=entry, qualified=inputs.delta_qualified
    )
    prepared_columns: tuple[ColumnInfo, ...] = match_target_nullability(
        adapter=adapter,
        connection=connection,
        entry=entry,
        delta_qualified=inputs.delta_qualified,
        delta_columns=inspect_runtime_relation_schema(
            adapter=adapter,
            connection=connection,
            database=inputs.target_database,
            schema=inputs.target_schema,
            name=inputs.delta_table,
        ),
        target_columns=inputs.target_columns,
        statement_recorder=statement_recorder,
    )
    warnings: tuple[str, ...] = tuple(
        f"model '{entry.name}' preserved existing target type for "
        f"'{inputs.target_qualified}.{target.name}': incoming {incoming.type} -> "
        f"target {target.type} (on_schema_change {effective_policy.value})"
        for incoming, target in preserved_columns
    )
    return prepared_columns, warnings


def _widenable_columns(
    *, on_schema_change: OnSchemaChange, incoming_columns: tuple[ColumnInfo, ...]
) -> tuple[ColumnInfo, ...]:
    """The incoming columns target nullability may widen to, under a policy that changes schema."""

    if on_schema_change in _SCHEMA_CHANGING_POLICIES:
        return incoming_columns
    return ()


def _insert_holds(
    *, adapter: BaseAdapter, on_schema_change: OnSchemaChange, target_type: str, delta_type: str
) -> bool:
    """Whether the target takes the delta's column as is, checking text length at INSERT."""

    dialect: str | None = adapter.sql_analysis_dialect_name
    return type_holds(target_type=target_type, delta_type=delta_type, dialect=dialect) or (
        on_schema_change in _INSERTING_POLICIES
        and text_insert_checks_length(
            target_type=target_type, delta_type=delta_type, dialect=dialect
        )
    )


def refuse_inserted_text_changes(
    *,
    adapter: BaseAdapter,
    connection: Any,
    on_schema_change: OnSchemaChange,
    target_columns: tuple[ColumnInfo, ...],
    delta_columns: tuple[ColumnInfo, ...],
    target_qualified: str,
    delta_qualified: str,
) -> None:
    """Refuse delta text the insert into the target would cut or change without an error."""

    target_map: dict[str, str] = {column_name_key(col.name): col.type for col in target_columns}
    collations: dict[str, str]
    recoded: frozenset[str]
    collations, recoded = target_text_collations(
        adapter=adapter,
        connection=connection,
        target_qualified=target_qualified,
        delta_qualified=delta_qualified,
    )
    refuse_altered_text(
        adapter=adapter,
        connection=connection,
        qualified=delta_qualified,
        columns=tuple(
            (column, target_map[column_name_key(column.name)])
            for column in delta_columns
            if column_name_key(column.name) in target_map
            and _inserted_text_changes(
                adapter=adapter,
                on_schema_change=on_schema_change,
                target_type=target_map[column_name_key(column.name)],
                delta_type=column.type,
                recoded=column_name_key(column.name) in recoded,
            )
        ),
        collations=collations,
    )


def _inserted_text_changes(
    *,
    adapter: BaseAdapter,
    on_schema_change: OnSchemaChange,
    target_type: str,
    delta_type: str,
    recoded: bool,
) -> bool:
    """Whether inserting the delta column may change its text: recoded, or retyped and kept."""

    dialect: str | None = adapter.sql_analysis_dialect_name
    holds: bool = type_holds(target_type=target_type, delta_type=delta_type, dialect=dialect)
    if recoded and holds:
        return True
    return (
        on_schema_change in _INSERTING_POLICIES
        and text_retyped(target_type=target_type, delta_type=delta_type, dialect=dialect)
        and not holds
        and (
            on_schema_change == OnSchemaChange.IGNORE
            or _insert_holds(
                adapter=adapter,
                on_schema_change=on_schema_change,
                target_type=target_type,
                delta_type=delta_type,
            )
        )
    )


def untyped_side(*, adapter: BaseAdapter, types: tuple[str, str]) -> bool:
    """Whether either type is the adapter's marker for a column with no type evidence."""
    return adapter.untyped_column_type is not None and adapter.untyped_column_type in types


def _apply_schema_change(
    *,
    context: ModelMaterializationContext,
    adapter: BaseAdapter,
    connection: Any,
    target_qualified: str,
    target_columns: tuple[ColumnInfo, ...],
    delta_columns: tuple[ColumnInfo, ...],
    on_schema_change: OnSchemaChange,
    statement_recorder: StatementRecorder,
    declared_columns: tuple[ColumnInfo, ...],
    bound_views: BoundViewGuard | None = None,
) -> tuple[str, ...]:
    """Inspect runtime schema diff, apply on_schema_change policy, return new warnings."""

    guard: BoundViewGuard = bound_views or BoundViewGuard()

    target_map: dict[str, str] = {column_name_key(col.name): col.type for col in target_columns}
    delta_map: dict[str, str] = {column_name_key(col.name): col.type for col in delta_columns}

    added: list[ColumnInfo] = []
    removed: list[str] = []
    type_changed: list[ColumnInfo] = []

    col: ColumnInfo
    for col in delta_columns:
        col_lower: str = column_name_key(col.name)
        if col_lower not in target_map:
            added.append(col)
        elif not untyped_side(
            adapter=adapter, types=(target_map[col_lower], col.type)
        ) and not _insert_holds(
            adapter=adapter,
            on_schema_change=on_schema_change,
            target_type=target_map[col_lower],
            delta_type=col.type,
        ):
            type_changed.append(col)

    for col in target_columns:
        col_lower = column_name_key(col.name)
        if col_lower not in delta_map:
            removed.append(col.name)

    widened: list[ColumnInfo] = []
    if on_schema_change != OnSchemaChange.FAIL:
        type_changed, widened = _split_decimal_widenings(
            adapter=adapter,
            target_map=target_map,
            type_changed=type_changed,
            model_name=context.entry.name,
            declared_names=frozenset(
                column_name_key(column.name)
                for column in (declared_columns if context.entry.type_enforcement else ())
            ),
        )

    has_diff: bool = bool(added or removed or type_changed or widened)

    if not has_diff:
        return ()

    if on_schema_change == OnSchemaChange.FAIL:
        diff_parts: list[str] = []
        if added:
            diff_parts.append(f"added columns: {', '.join(c.name for c in added)}")
        if removed:
            diff_parts.append(f"removed columns: {', '.join(removed)}")
        if type_changed:
            diff_parts.append(f"type changes: {', '.join(c.name for c in type_changed)}")
        raise ExecutorInputError(
            f"schema change detected and on_schema_change is set to fail: {'; '.join(diff_parts)}"
        )

    if on_schema_change == OnSchemaChange.APPEND_NEW_COLUMNS and type_changed:
        raise ExecutorInputError(
            f"append_new_columns does not support type changes: "
            f"{', '.join(c.name for c in type_changed)}"
        )

    _widen_columns(
        context=context,
        target_qualified=target_qualified,
        target_columns=target_columns,
        columns=tuple(widened),
        on_schema_change=on_schema_change,
        statement_recorder=statement_recorder,
        guard=guard,
    )

    if on_schema_change == OnSchemaChange.IGNORE:
        ignored_warnings: list[str] = []
        if added:
            ignored_warnings.append(
                f"schema change ignored: new columns in delta not added to target: "
                f"{', '.join(c.name for c in added)}"
            )
        if removed:
            ignored_warnings.append(
                f"schema change ignored: target columns not in delta: {', '.join(removed)}"
            )
        if type_changed:
            ignored_warnings.append(
                f"schema change ignored: type changes detected: "
                f"{', '.join(c.name for c in type_changed)}"
            )
        return tuple(ignored_warnings)

    if on_schema_change == OnSchemaChange.APPEND_NEW_COLUMNS:
        if not added:
            return ()
        with OperationLifecycle(
            operation_kind="warehouse",
            operation_name="schema_synchronization",
            attributes=OperationAttributes(
                phase="apply",
                strategy="append_new_columns",
                adapter=canonicalize_operation_adapter(adapter.adapter_name),
                target_kind="relation",
            ),
        ) as lifecycle:
            adapter.add_columns(
                connection=connection,
                destination=target_qualified,
                columns=tuple(added),
                statement_recorder=statement_recorder,
            )
            lifecycle.completed(metadata={"changed_count": len(added), "added_count": len(added)})
        return ()

    if on_schema_change == OnSchemaChange.SYNC_ALL_COLUMNS:
        with (
            OperationLifecycle(
                operation_kind="warehouse",
                operation_name="schema_synchronization",
                attributes=OperationAttributes(
                    phase="apply",
                    strategy="sync_all_columns",
                    adapter=canonicalize_operation_adapter(adapter.adapter_name),
                    target_kind="relation",
                ),
            ) as lifecycle,
            guard.transaction(),
        ):
            if removed or type_changed:
                _ = guard.release()
            if added:
                adapter.add_columns(
                    connection=connection,
                    destination=target_qualified,
                    columns=tuple(added),
                    statement_recorder=statement_recorder,
                )
            if removed:
                adapter.drop_columns(
                    connection=connection,
                    destination=target_qualified,
                    column_names=tuple(removed),
                    statement_recorder=statement_recorder,
                )
            if type_changed:
                adapter.alter_column_types(
                    connection=connection,
                    destination=target_qualified,
                    columns=tuple(type_changed),
                    statement_recorder=statement_recorder,
                )
            _ = guard.rebind()
            lifecycle.completed(
                metadata={
                    "changed_count": len(added) + len(removed) + len(type_changed),
                    "added_count": len(added),
                    "removed_count": len(removed),
                    "altered_count": len(type_changed),
                }
            )
        return ()

    return ()


def _decimal_widening(
    *, adapter: BaseAdapter, model_name: str, stored: ColumnInfo, incoming: ColumnInfo
) -> ColumnInfo | None:
    """The decimal type `stored` widens to so it also holds `incoming`, or None if not decimals."""

    union: tuple[int, int] | None = decimal_union(
        stored=stored.type, incoming=incoming.type, dialect=adapter.sql_analysis_dialect_name
    )
    if union is None:
        return None
    precision, scale = union
    nullable: bool = bool(_NULLABLE_TYPE.match(incoming.type)) and not _NULLABLE_TYPE.match(
        stored.type
    )
    if not nullable and decimal_union(
        stored=stored.type, incoming=stored.type, dialect=adapter.sql_analysis_dialect_name
    ) == (precision, scale):
        return stored
    if precision > MAX_DECIMAL_PRECISION:
        raise ExecutorInputError(
            f"column '{stored.name}' cannot widen from {stored.type} to hold {incoming.type}: "
            f"it would need {precision} digits with {scale} after the point, more than "
            f"{MAX_DECIMAL_PRECISION}",
            code=RUN_SCHEMA_CHANGE_FAILED_CODE,
            help=(
                "cast the column in the model to the decimal type it should store, or rebuild "
                f"the table with `sqb build --full-refresh --select {model_name}`"
            ),
        )
    decimal_type: str = f"DECIMAL({precision},{scale})"
    widened, replaced = _STORED_DECIMAL.subn(
        decimal_type, incoming.type if nullable else stored.type, count=1
    )
    return ColumnInfo(name=stored.name, type=widened if replaced else decimal_type)


def _split_decimal_widenings(
    *,
    adapter: BaseAdapter,
    target_map: dict[str, str],
    type_changed: list[ColumnInfo],
    declared_names: frozenset[str],
    model_name: str,
) -> tuple[list[ColumnInfo], list[ColumnInfo]]:
    """Type changes that are not decimal widenings, then the target columns to widen."""

    remaining: list[ColumnInfo] = []
    widened: list[ColumnInfo] = []
    column: ColumnInfo
    for column in type_changed:
        if column_name_key(column.name) in declared_names:
            remaining.append(column)
            continue
        stored: ColumnInfo = ColumnInfo(
            name=column.name, type=target_map[column_name_key(column.name)]
        )
        widening: ColumnInfo | None = _decimal_widening(
            adapter=adapter, model_name=model_name, stored=stored, incoming=column
        )
        if widening is None:
            remaining.append(column)
        elif widening is not stored:
            widened.append(widening)
    return remaining, widened


def _widen_columns(
    *,
    context: ModelMaterializationContext,
    target_qualified: str,
    target_columns: tuple[ColumnInfo, ...],
    columns: tuple[ColumnInfo, ...],
    on_schema_change: OnSchemaChange,
    statement_recorder: StatementRecorder,
    guard: BoundViewGuard,
) -> None:
    """Widen `columns` in place, or rebuild the table with them where the warehouse cannot."""

    if not columns:
        return
    adapter: BaseAdapter = context.adapter
    stored: dict[str, ColumnInfo] = {column_name_key(c.name): c for c in target_columns}
    in_place: bool = adapter.alters_column_types_in_place(
        connection=context.connection,
        destination=target_qualified,
        changes=tuple((stored[column_name_key(c.name)], c) for c in columns),
    )
    with OperationLifecycle(
        operation_kind="warehouse",
        operation_name="schema_synchronization",
        attributes=OperationAttributes(
            phase="apply",
            strategy=(
                on_schema_change.value if on_schema_change.value in OPERATION_STRATEGIES else None
            ),
            adapter=canonicalize_operation_adapter(adapter.adapter_name),
            target_kind="relation",
        ),
    ) as lifecycle:
        if in_place:
            blockers: tuple[str, ...] = adapter.column_alter_blockers(
                connection=context.connection,
                destination=target_qualified,
                column_names=tuple(c.name for c in columns),
            )
            if blockers:
                raise ExecutorInputError(
                    f"{_widening_subject(context=context, columns=columns)}, and the warehouse "
                    f"cannot alter them in place: {'; '.join(blockers)}",
                    code=RUN_SCHEMA_CHANGE_FAILED_CODE,
                    help=_widening_help(context=context),
                )
            with guard.transaction():
                _ = guard.release()
                adapter.alter_column_types(
                    connection=context.connection,
                    destination=target_qualified,
                    columns=columns,
                    statement_recorder=statement_recorder,
                )
                _ = guard.rebind()
        else:
            _rebuild_widened(
                context=context,
                target_columns=target_columns,
                columns=columns,
                statement_recorder=statement_recorder,
                guard=guard,
            )
        lifecycle.completed(metadata={"changed_count": len(columns), "altered_count": len(columns)})


def _rebuild_widened(
    *,
    context: ModelMaterializationContext,
    target_columns: tuple[ColumnInfo, ...],
    columns: tuple[ColumnInfo, ...],
    statement_recorder: StatementRecorder,
    guard: BoundViewGuard,
) -> None:
    """Copy the table with `columns` cast wider, then promote it like a table build."""

    adapter: BaseAdapter = context.adapter
    targets: TableTargets = resolve_table_targets(
        adapter=adapter, destination=context.entry.destination
    )
    widened: dict[str, str] = {column_name_key(c.name): c.type for c in columns}
    selected: str = ", ".join(
        (
            f"CAST({adapter.render_identifier(c.name)} AS {widened[column_name_key(c.name)]}) "
            f"AS {adapter.render_identifier(c.name)}"
        )
        if column_name_key(c.name) in widened
        else adapter.render_identifier(c.name)
        for c in target_columns
    )
    _refuse_rebuild_losses(
        context=context,
        columns=columns,
        losses=adapter.table_rebuild_losses(
            connection=context.connection, live=targets.target_qualified
        ),
    )
    create_intermediate_table(
        adapter=adapter,
        connection=context.connection,
        destination=targets.staging_qualified,
        sql=f"SELECT {selected} FROM {targets.target_qualified}",
        config=model_table_config(context.entry),
        statement_recorder=statement_recorder,
    )
    try:
        _refuse_rebuild_losses(
            context=context,
            columns=columns,
            losses=adapter.widened_rebuild_losses(
                connection=context.connection,
                live=targets.target_qualified,
                rebuilt=targets.staging_qualified,
            ),
        )
        promote_relation_to_destination(
            adapter=adapter,
            connection=context.connection,
            origin_relation=targets.staging_qualified,
            destination_relation=targets.target_qualified,
            destination_database=targets.target_database,
            destination_schema=targets.target_schema,
            destination_name=targets.target_table,
            statement_recorder=statement_recorder,
            bound_views=guard,
        )
    except Exception:
        _discard_rebuilt_copy(
            context=context, targets=targets, statement_recorder=statement_recorder
        )
        raise
    write_model_comments(
        context=context,
        name=targets.target_table,
        is_view=False,
        created=True,
        statement_recorder=statement_recorder,
    )


def _refuse_rebuild_losses(
    *,
    context: ModelMaterializationContext,
    columns: tuple[ColumnInfo, ...],
    losses: tuple[str, ...],
) -> None:
    """Refuse a widening whose rebuild would drop `losses` from the live table."""

    if losses:
        raise ExecutorInputError(
            f"{_widening_subject(context=context, columns=columns)}, which rebuilds the table, "
            f"and the rebuild would drop {'; '.join(losses)}",
            code=RUN_SCHEMA_CHANGE_FAILED_CODE,
            help=_widening_help(context=context),
        )


def _discard_rebuilt_copy(
    *,
    context: ModelMaterializationContext,
    targets: TableTargets,
    statement_recorder: StatementRecorder,
) -> None:
    """Drop the rebuilt copy beside a live table that remains, else say it is kept."""

    adapter: BaseAdapter = context.adapter
    dropped: bool = False
    with suppress(Exception):
        invalidate_cached_relations(adapter=adapter, qualified_names=(targets.target_qualified,))
        if cached_relation_exists(
            adapter=adapter,
            connection=context.connection,
            database=targets.target_database,
            schema=targets.target_schema,
            name=targets.target_table,
        ):
            adapter.drop_table(
                connection=context.connection,
                destination=targets.staging_qualified,
                statement_recorder=statement_recorder,
            )
            dropped = True
    if dropped:
        return
    statement_recorder.log(message=f"{STAGING_KEPT}: {targets.staging_qualified}")


def _widening_subject(
    *, context: ModelMaterializationContext, columns: tuple[ColumnInfo, ...]
) -> str:
    """The opening of an error refusing to widen `columns` of the model."""

    return (
        f"model '{context.entry.name}' needs wider types for "
        f"{', '.join(f'{c.name} ({c.type})' for c in columns)}"
    )


def _widening_help(*, context: ModelMaterializationContext) -> str:
    """How to get past a refused widening."""

    return (
        f"rebuild the table deliberately with `sqb build --full-refresh --select "
        f"{context.entry.name}` and reapply anything it drops, or cast the column in the model "
        "to the type it stores"
    )


def _cursor_replacement_key(
    *, entry: ModelPlanEntry, unique_key: tuple[str, ...]
) -> tuple[str, ...]:
    """The key whose rows a cursor delete_insert also replaces; a microbatch keeps its window."""

    if entry.incremental_mode == IncrementalMode.MICROBATCH:
        return ()
    return unique_key


def _window_tokens(bounds: CursorBounds | None) -> tuple[str | None, str | None]:
    """The replay window's start and end as the DML renders them, or Nones without a window."""

    if bounds is None:
        return None, None
    return sentinel_to_token(sentinel=bounds.start), sentinel_to_token(sentinel=bounds.end)


def _check_text_cursors(*, context: ModelMaterializationContext, relation: str) -> None:
    """Check each row because warehouse collations can treat malformed text as equal."""

    entry: ModelPlanEntry = context.entry
    if entry.cursor_format is None or entry.cursor_column is None:
        return
    column: str = context.adapter.render_identifier(entry.cursor_column)
    cursor: Any = context.adapter.execute(
        connection=context.connection,
        sql=f"SELECT {column} FROM {relation} WHERE {column} IS NOT NULL",
    )
    while (row := cursor.fetchone()) is not None:
        parse_text_cursor(value=row[0], cursor_format=entry.cursor_format)


def refuse_rows_outside_window(
    *,
    context: ModelMaterializationContext,
    delta_qualified: str,
    cursor_window: tuple[str | None, str | None],
    unit: str,
    window: str,
) -> int | None:
    """Count staged rows and refuse those a window-replaced load or cursor append excludes."""

    _check_text_cursors(context=context, relation=delta_qualified)
    entry: ModelPlanEntry = context.entry
    cursor_column: str | None = entry.cursor_column
    cursor_start, cursor_end = cursor_window
    if _is_cursor_append(entry=entry) and _is_bounded(token=cursor_end, sentinel=BoundSentinel.END):
        _refuse_rows_past_window_end(
            context=context,
            staged_qualified=delta_qualified,
            cursor_end=cursor_end or "",
            unit=unit,
            window=window,
        )
        return None
    if (
        entry.incremental_strategy != IncrementalStrategy.DELETE_INSERT
        or cursor_column is None
        or cursor_start is None
        or cursor_end is None
        or _cursor_replacement_key(entry=entry, unique_key=entry.replace_key or entry.unique_key)
    ):
        return None
    adapter: Any = context.adapter
    column: str = adapter.render_identifier(cursor_column)
    operand: str = adapter.render_cursor_operand(
        expression=column, cursor_type=CursorKind.TEXT if entry.cursor_format else entry.cursor_type
    )
    inside: str = adapter.render_cursor_window(
        column_sql=column,
        cursor_start=cursor_text(value=cursor_start, cursor_format=entry.cursor_format),
        cursor_end=cursor_text(value=cursor_end, cursor_format=entry.cursor_format),
        cursor_type=CursorKind.TEXT if entry.cursor_format else entry.cursor_type,
    )
    row: Any = adapter.execute(
        connection=context.connection,
        sql=(
            f"SELECT COUNT(*), COUNT({operand}), COUNT(CASE WHEN {inside} THEN 1 END), "
            f"{adapter.render_cursor_bound(function='MIN', operand=operand)}, "
            f"{adapter.render_cursor_bound(function='MAX', operand=operand)} "
            f"FROM {delta_qualified}"
        ),
    ).fetchone()
    staged: int = int(row[0])
    with_cursor: int = int(row[1])
    outside: int = with_cursor - int(row[2])
    without_cursor: int = staged - with_cursor
    if outside == 0 and without_cursor == 0:
        return staged
    cursor_type: str = entry.cursor_type or CursorType.TIMESTAMP
    found: list[str] = [
        *(
            [
                f"{outside} rows with {cursor_column} outside it, staged {cursor_column} from "
                f"{render(value=parse(raw=row[3], cursor_type=cursor_type))} to "
                f"{render(value=parse(raw=row[4], cursor_type=cursor_type))}"
            ]
            if outside
            else []
        ),
        *([f"{without_cursor} rows without a {cursor_column}"] if without_cursor else []),
    ]
    raise ExecutorInputError(
        f"model '{entry.name}' produced rows outside the {unit} window {window}: "
        f"{'; '.join(found)}. "
        f"A {unit} replaces only rows inside its window, so later runs would duplicate or lose "
        f"these rows. {NOTHING_WRITTEN.format(unit=unit)}",
        code=RUN_ROWS_OUTSIDE_WINDOW_CODE,
        help=(
            "set cursor to an output column that carries the input's cursor unchanged, or drop "
            f"these rows on purpose by filtering the model's output on {cursor_column} >= "
            f"__cursor_start() AND {cursor_column} < __cursor_end()"
        ),
    )


def refuse_null_merge_keys(
    *, context: ModelMaterializationContext, delta_qualified: str, unit: str
) -> None:
    """Refuse a merge whose staged rows hold a NULL in a unique key column, before any write."""

    entry: ModelPlanEntry = context.entry
    if entry.incremental_strategy != IncrementalStrategy.MERGE or not entry.unique_key:
        return
    adapter: Any = context.adapter
    checks: list[str] = [
        f"{adapter.render_identifier(column)} IS NULL" for column in entry.unique_key
    ]
    counts: str = ", ".join(f"COUNT(CASE WHEN {check} THEN 1 END)" for check in checks)
    row: Any = adapter.execute(
        connection=context.connection,
        sql=(
            f"SELECT COUNT(CASE WHEN {' OR '.join(checks)} THEN 1 END), {counts} "
            f"FROM {delta_qualified}"
        ),
    ).fetchone()
    refused: int = int(row[0])
    if refused == 0:
        return
    found: str = "; ".join(
        f"{column} in {int(count)} rows"
        for column, count in zip(entry.unique_key, row[1:], strict=True)
        if int(count)
    )
    raise ExecutorInputError(
        f"model '{entry.name}' produced {refused} rows with a NULL unique_key ({found}). "
        "A merge matches rows by key equality, which a NULL never satisfies, so every run would "
        f"insert these rows again. {NOTHING_WRITTEN.format(unit=unit)}",
        code=RUN_NULL_MERGE_KEY_CODE,
        help=(
            "filter out or COALESCE the NULL keys in the model's output, or use "
            "incremental_strategy delete_insert, which replaces rows whose key holds a NULL"
        ),
    )


def first_build_window_refusal(
    *,
    context: ModelMaterializationContext,
    built: tuple[str, str],
    promoted: bool,
    state: TableLifecycleState,
) -> ModelExecutionResult | tuple[str, ...]:
    """Refuse a first build of rows outside its window or with NULL or repeated keys; else notes."""

    built_qualified, built_name = built
    skipped: str | None = None
    try:
        with diagnostics_context(sqlbuild_phase="dml", sqlbuild_action_name="check_window"):
            _check_first_build_rows_in_window(context=context, staged_qualified=built_qualified)
            if keyed_write(context.entry):
                refuse_null_merge_keys(
                    context=context, delta_qualified=built_qualified, unit="build"
                )
            skipped = first_build_repeated_keys(
                context=context,
                built=(built_qualified, built_name),
                statement_recorder=state.statement_recorder,
            )
    except Exception as exc:
        if not promoted:
            return build_failed_result(
                entry=context.entry,
                phase=ExecutionPhase.STAGING,
                error=exc,
                staging_relation=built_qualified,
                warnings=state.warnings,
                audit_results=state.audit_results,
                statement_recorder=state.statement_recorder,
                hook_results=state.hook_results,
            )
        drop_error: Exception | None = _drop_refused_target(
            context=context, target_qualified=built_qualified, state=state
        )
        failure: ExecutorInputError = ExecutorInputError(
            _replaced_target_message(
                refusal=exc, target_qualified=built_qualified, drop_error=drop_error
            ),
            code=error_code(error=exc, fallback_code=RUN_STAGING_FAILED_CODE),
            help=error_help(exc),
        )
        vars(failure)["failed_sql"] = getattr(exc, "failed_sql", None)
        return build_failed_result(
            entry=context.entry,
            phase=ExecutionPhase.STAGING,
            error=failure,
            promoted_relation=None if drop_error is None else built_qualified,
            warnings=state.warnings,
            audit_results=state.audit_results,
            statement_recorder=state.statement_recorder,
            hook_results=state.hook_results,
        )
    return () if skipped is None else (skipped,)


def _drop_refused_target(
    *, context: ModelMaterializationContext, target_qualified: str, state: TableLifecycleState
) -> Exception | None:
    """Drop a refused immediate build's target, returning the error if the drop failed."""

    try:
        with diagnostics_context(sqlbuild_phase="cleanup", sqlbuild_action_name="drop_target"):
            context.adapter.drop_table(
                connection=context.connection,
                destination=target_qualified,
                statement_recorder=state.statement_recorder,
            )
    except Exception as exc:
        return exc
    return None


def _replaced_target_message(
    *, refusal: Exception, target_qualified: str, drop_error: Exception | None
) -> str:
    """The refusal of a build that already replaced its target, ending with what became of it."""

    message: str = str(refusal)
    reason: str = message.removesuffix(NOTHING_WRITTEN.format(unit="build"))
    if reason == message:
        reason = f"{message}. "
    replaced: str = f"This build had already replaced {target_qualified}"
    if drop_error is None:
        return f"{reason}{replaced}, so it was dropped and the next run builds it from the start"
    return (
        f"{reason}{replaced}, and dropping it failed: {drop_error}. Drop {target_qualified} "
        "before the next run, or that run starts from the refused rows' cursor"
    )


def _check_first_build_rows_in_window(
    *, context: ModelMaterializationContext, staged_qualified: str
) -> None:
    """Refuse a first build whose staged rows the next run's window would skip or never replace."""

    entry: ModelPlanEntry = context.entry
    cursor_start, cursor_end = _window_tokens(entry.cursor_bounds)
    window_replaced: bool = (
        entry.incremental_strategy == IncrementalStrategy.DELETE_INSERT
        and entry.incremental_mode != IncrementalMode.MICROBATCH
        and not _cursor_replacement_key(
            entry=entry, unique_key=entry.replace_key or entry.unique_key
        )
    )
    if (
        entry.cursor_column is None
        or not (_is_cursor_append(entry=entry) or window_replaced)
        or not _is_bounded(token=cursor_end, sentinel=BoundSentinel.END)
    ):
        _check_text_cursors(context=context, relation=staged_qualified)
        return
    window: str = f"{cursor_start}..{cursor_end}"
    if window_replaced and _is_bounded(token=cursor_start, sentinel=BoundSentinel.START):
        refuse_rows_outside_window(
            context=context,
            delta_qualified=staged_qualified,
            cursor_window=(cursor_start, cursor_end),
            unit="build",
            window=window,
        )
        return
    _check_text_cursors(context=context, relation=staged_qualified)
    _refuse_rows_past_window_end(
        context=context,
        staged_qualified=staged_qualified,
        cursor_end=cursor_end or "",
        unit="build",
        window=window,
    )


def _is_cursor_append(*, entry: ModelPlanEntry) -> bool:
    """Whether the next run of `entry` starts from the largest cursor it wrote."""

    return (
        entry.incremental_strategy == IncrementalStrategy.APPEND
        and entry.incremental_mode != IncrementalMode.MICROBATCH
        and entry.cursor_column is not None
    )


def _is_bounded(*, token: str | None, sentinel: BoundSentinel) -> bool:
    """Whether a rendered window bound is a concrete value rather than absent or unbounded."""

    return token is not None and sentinel_from_token(token=token) != sentinel


def _refuse_rows_past_window_end(
    *,
    context: ModelMaterializationContext,
    staged_qualified: str,
    cursor_end: str,
    unit: str,
    window: str,
) -> None:
    """Refuse staged cursor rows at or past the window end, where the next run starts."""

    entry: ModelPlanEntry = context.entry
    cursor_column: str = entry.cursor_column or ""
    adapter: Any = context.adapter
    column: str = adapter.render_identifier(cursor_column)
    operand: str = adapter.render_cursor_operand(
        expression=column, cursor_type=CursorKind.TEXT if entry.cursor_format else entry.cursor_type
    )
    end_literal: str = adapter.render_cursor_bound_literal(
        value=cursor_text(value=cursor_end, cursor_format=entry.cursor_format),
        cursor_type=CursorKind.TEXT if entry.cursor_format else entry.cursor_type,
    )
    row: Any = adapter.execute(
        connection=context.connection,
        sql=(
            f"SELECT COUNT(*), COUNT(CASE WHEN {operand} >= {end_literal} THEN 1 END), "
            f"{adapter.render_cursor_bound(function='MAX', operand=operand)} "
            f"FROM {staged_qualified}"
        ),
    ).fetchone()
    ahead: int = int(row[1])
    if ahead == 0:
        return
    cursor_type: str = entry.cursor_type or CursorType.TIMESTAMP
    raise ExecutorInputError(
        f"model '{entry.name}' produced rows past the end of the {unit} window {window}: "
        f"{ahead} rows with {cursor_column} at or after its end, staged {cursor_column} up to "
        f"{render(value=parse(raw=row[2], cursor_type=cursor_type))}. "
        f"The next run starts from the largest {cursor_column} written, so it would skip the "
        f"input rows before it. {NOTHING_WRITTEN.format(unit=unit)}",
        code=RUN_ROWS_OUTSIDE_WINDOW_CODE,
        help=(
            "set cursor to an output column that carries the input's cursor unchanged, or drop "
            f"these rows on purpose by filtering the model's output on {cursor_column} < "
            "__cursor_end()"
        ),
    )


def _apply_delta(
    *,
    context: ModelMaterializationContext,
    relations: tuple[str, str],
    columns: tuple[tuple[ColumnInfo, ...], tuple[ColumnInfo, ...]],
    cursor_window: tuple[str | None, str | None],
    statement_recorder: StatementRecorder,
) -> str | None:
    """Check the delta against its window, apply it, update comments; the newest_by skip note."""

    delta_qualified, target_qualified = relations
    cursor_start, cursor_end = cursor_window
    refuse_rows_outside_window(
        context=context,
        delta_qualified=delta_qualified,
        cursor_window=cursor_window,
        unit="replay",
        window=f"{cursor_start}..{cursor_end}",
    )
    _, skipped = _execute_dml(
        context=context,
        target_qualified=target_qualified,
        delta_qualified=delta_qualified,
        target_columns=columns[1],
        delta_columns=columns[0],
        cursor_start=cursor_start,
        cursor_end=cursor_end,
        statement_recorder=statement_recorder,
    )
    write_model_comments(
        context=context,
        name=context.entry.destination.name,
        is_view=False,
        created=False,
        statement_recorder=statement_recorder,
    )
    return skipped


def _execute_dml(
    *,
    context: ModelMaterializationContext,
    target_qualified: str,
    delta_qualified: str,
    target_columns: tuple[ColumnInfo, ...],
    delta_columns: tuple[ColumnInfo, ...],
    cursor_start: str | None = None,
    cursor_end: str | None = None,
    statement_recorder: StatementRecorder,
) -> tuple[int | None, str | None]:
    """Execute the incremental DML from delta into target; rows written and newest_by skip note."""

    adapter: BaseAdapter = context.adapter
    entry: ModelPlanEntry = context.entry
    strategy: str | None = entry.incremental_strategy

    target_col_set: frozenset[str] = frozenset(column_name_key(col.name) for col in target_columns)
    intersection_names: tuple[str, ...] = tuple(
        col.name for col in delta_columns if column_name_key(col.name) in target_col_set
    )
    dml_columns: tuple[str, ...] = intersection_names
    projection: str = ", ".join(adapter.render_identifier(name) for name in intersection_names)
    cursor_column: str | None = entry.cursor_column
    window: tuple[str, str] | None = None
    if strategy == IncrementalStrategy.DELETE_INSERT and cursor_column is not None:
        if cursor_start is None or cursor_end is None:
            raise cursor_window_unavailable_error(entry=entry)
        window = (
            cursor_text(value=cursor_start, cursor_format=entry.cursor_format),
            cursor_text(value=cursor_end, cursor_format=entry.cursor_format),
        )
    cursor_type: str | None = CursorKind.TEXT if entry.cursor_format else entry.cursor_type
    dml_sql: str = f"SELECT {projection} FROM {delta_qualified}"
    skipped: str | None = None
    if entry.newest_by and keyed_write(entry):
        dml_sql, skipped = newest_rows(
            context=context,
            relations=(delta_qualified, target_qualified),
            columns=intersection_names,
            replaced=None
            if window is None or cursor_column is None
            else adapter.render_cursor_window(
                column_sql=f"__sqlbuild_target.{adapter.render_identifier(cursor_column)}",
                cursor_start=window[0],
                cursor_end=window[1],
                cursor_type=cursor_type,
            ),
        )
    written: int | None = _write_delta(
        context=context,
        target_qualified=target_qualified,
        sql=dml_sql,
        columns=dml_columns,
        window=window,
        statement_recorder=statement_recorder,
    )
    return written, skipped


def _write_delta(
    *,
    context: ModelMaterializationContext,
    target_qualified: str,
    sql: str,
    columns: tuple[str, ...],
    window: tuple[str, str] | None,
    statement_recorder: StatementRecorder,
) -> int | None:
    """Write `sql`'s rows into the target by the model's strategy; `window` bounds a cursor one."""

    adapter: BaseAdapter = context.adapter
    connection: Any = context.connection
    entry: ModelPlanEntry = context.entry
    strategy: str | None = entry.incremental_strategy
    unique_key: tuple[str, ...] = entry.replace_key or entry.unique_key

    if strategy == IncrementalStrategy.APPEND:
        return adapter.append(
            connection=connection,
            destination=target_qualified,
            sql=sql,
            columns=columns,
            statement_recorder=statement_recorder,
        )

    if strategy == IncrementalStrategy.DELETE_INSERT:
        if window is not None and entry.cursor_column is not None:
            return adapter.delete_insert_cursor(
                connection=connection,
                destination=target_qualified,
                sql=sql,
                cursor_column=entry.cursor_column,
                cursor_start=window[0],
                cursor_end=window[1],
                columns=columns,
                statement_recorder=statement_recorder,
                key=ReplacementKey(
                    columns=_cursor_replacement_key(entry=entry, unique_key=unique_key),
                    groups=bool(entry.replace_key),
                ),
                cursor_type=CursorKind.TEXT if entry.cursor_format else entry.cursor_type,
            )
        return adapter.delete_insert(
            connection=connection,
            destination=target_qualified,
            sql=sql,
            key=ReplacementKey(columns=unique_key, groups=bool(entry.replace_key)),
            columns=columns,
            statement_recorder=statement_recorder,
        )

    if strategy == IncrementalStrategy.MERGE:
        return adapter.merge(
            connection=connection,
            destination=target_qualified,
            sql=sql,
            unique_key=unique_key,
            statement_recorder=statement_recorder,
            exclude_columns=entry.merge_exclude_columns,
        )

    raise ExecutorInputError(f"unsupported incremental strategy: {strategy}")


def _drop_delta(
    *,
    adapter: BaseAdapter,
    connection: Any,
    delta_qualified: str,
    statement_recorder: StatementRecorder,
) -> None:
    """Drop the delta relation once the target no longer needs it."""

    with diagnostics_context(sqlbuild_phase="cleanup", sqlbuild_action_name="drop_delta"):
        adapter.drop_table(
            connection=connection,
            destination=delta_qualified,
            statement_recorder=statement_recorder,
        )
