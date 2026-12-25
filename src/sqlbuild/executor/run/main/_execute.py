"""Single-model table execution lifecycle."""

from __future__ import annotations

from dataclasses import replace
from typing import Any

from dagnet.diagnostics.main.diagnostics_context import diagnostics_context

from sqlbuild._native import (
    PROJECT_CONFIG_FILENAME,
    SETTINGS_SECTION,
    STAGED_PROMOTION_MODE,
    TABLE_PROMOTION_MODE_SETTING_KEY,
    Fingerprint,
    MaterializationType,
    ModelPlanEntry,
    setting_help,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import ColumnInfo, RelationGrant
from sqlbuild.adapter.contract.types import TablePromotionMode
from sqlbuild.adapter.relations.main.cached_relation_exists import cached_relation_exists
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.auditing.main._audit_failure_message import audit_failure_message
from sqlbuild.executor.auditing.models import AuditExecutionResult
from sqlbuild.executor.run._helpers.execution.final_audits import run_final_model_audits
from sqlbuild.executor.run._helpers.execution.hook_phases import (
    run_post_hook_phase,
    run_pre_hook_phase,
)
from sqlbuild.executor.run._helpers.execution.promotion import (
    apply_kept_grants,
    kept_table_grants,
    promote_relation_to_destination,
)
from sqlbuild.executor.run._helpers.execution.results import (
    build_failed_result,
    build_skipped_result,
    finish_table_lifecycle,
)
from sqlbuild.executor.run._helpers.execution.results import (
    with_waiting_on_empty_inputs_warning as with_waiting_on_empty_inputs_warning,
)
from sqlbuild.executor.run._helpers.execution.schema import inspect_runtime_relation_schema
from sqlbuild.executor.run._helpers.execution.staging import (
    create_staging_relation,
    finish_staging,
    promoted_comments_failure,
)
from sqlbuild.executor.run._helpers.execution.table_config import model_table_config
from sqlbuild.executor.run._helpers.execution.table_targets import resolve_table_targets
from sqlbuild.executor.run._helpers.materializations.comments import write_model_comments
from sqlbuild.executor.run._helpers.materializations.custom import (
    execute_custom_entry as execute_custom_entry,
)
from sqlbuild.executor.run._helpers.materializations.declared_keys import apply_model_declared_keys
from sqlbuild.executor.run._helpers.materializations.dynamic import (
    execute_dynamic_entry as execute_dynamic_entry,
)
from sqlbuild.executor.run._helpers.materializations.incremental import (
    execute_incremental_entry as execute_incremental_entry,
)
from sqlbuild.executor.run._helpers.materializations.incremental import (
    first_build_window_refusal,
)
from sqlbuild.executor.run._helpers.materializations.microbatch import (
    execute_microbatch_entry as execute_microbatch_entry,
)
from sqlbuild.executor.run._helpers.materializations.snapshot import (
    execute_snapshot_entry as execute_snapshot_entry,
)
from sqlbuild.executor.run._helpers.materializations.table_cursor import (
    resolve_table_cursor,
    result_with_cursor_safety,
)
from sqlbuild.executor.run._helpers.materializations.view import (
    execute_view_entry as execute_view_entry,
)
from sqlbuild.executor.run._helpers.validation.contracts import (
    declared_order_sql,
    validate_runtime_contract,
)
from sqlbuild.executor.run.constants import TABLE_ALREADY_REPLACED, TABLE_NOT_REPLACED
from sqlbuild.executor.run.models import (
    FinalAuditRun,
    HookExecutionResult,
    ModelExecutionResult,
    ModelMaterializationContext,
    PostHookPhaseOutcome,
    TableCursorResolution,
    TableLifecycleState,
    TableTargets,
)
from sqlbuild.executor.run.types import ExecutionPhase


def execute_table_entry(
    *,
    context: ModelMaterializationContext,
    declared_columns: tuple[ColumnInfo, ...],
    promotion_mode: TablePromotionMode,
    is_full_refresh: bool = False,
) -> ModelExecutionResult:
    """Execute one table model through its full materialization lifecycle."""

    entry: ModelPlanEntry = context.entry
    adapter: BaseAdapter = context.adapter
    connection: Any = context.connection
    targets: TableTargets = resolve_table_targets(adapter=adapter, destination=entry.destination)
    warnings: list[str] = []
    audit_results: list[AuditExecutionResult] = []
    hook_results: list[HookExecutionResult] = []
    statement_recorder: StatementRecorder = StatementRecorder()
    try:
        cursor_resolution: TableCursorResolution = resolve_table_cursor(
            context=context,
            targets=targets,
            is_full_refresh=is_full_refresh,
        )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.STAGING,
            error=exc,
            error_prefix="failed to resolve runtime cursor bounds",
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
        )
    if cursor_resolution.bounds is not None:
        entry = replace(entry, cursor_bounds=cursor_resolution.bounds)
        context = replace(context, entry=entry)
    if cursor_resolution.empty_cursor_inputs:
        entry = replace(
            entry,
            empty_cursor_inputs=cursor_resolution.empty_cursor_inputs,
            waiting_on_empty_inputs=cursor_resolution.waiting_on_empty_inputs,
        )
        context = replace(context, entry=entry)
    if cursor_resolution.warning is not None:
        warnings.append(cursor_resolution.warning)

    try:
        if not context.schema_prepared:
            adapter.ensure_schema(
                connection=connection,
                database=targets.target_database,
                schema=targets.target_schema,
                statement_recorder=statement_recorder,
            )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.PRE_HOOK,
            error=exc,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
        )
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
        resolved_sql: str = declared_order_sql(
            adapter=adapter, connection=connection, entry=entry, sql=cursor_resolution.resolved_sql
        )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.STAGING,
            error=exc,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
        )

    state: TableLifecycleState = TableLifecycleState(
        warnings=warnings,
        audit_results=audit_results,
        statement_recorder=statement_recorder,
        hook_results=hook_results,
        resolved_sql=resolved_sql,
    )

    if promotion_mode == TablePromotionMode.STAGED:
        result: ModelExecutionResult = _staged_lifecycle(
            context=context,
            targets=targets,
            state=state,
            declared_columns=declared_columns,
        )
        return result_with_cursor_safety(result=result, entry=entry)

    if entry.contract_enforced:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.CONTRACT,
            error=ExecutorInputError(
                f"model '{entry.name}': contract enforced requires staged table promotion; "
                "immediate table promotion cannot validate runtime output before target mutation",
                code="K011",
            ),
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
        )

    result = _immediate_lifecycle(
        context=context,
        targets=targets,
        state=state,
        declared_columns=declared_columns,
    )
    return result_with_cursor_safety(result=result, entry=entry)


def _staged_lifecycle(
    *,
    context: ModelMaterializationContext,
    targets: TableTargets,
    state: TableLifecycleState,
    declared_columns: tuple[ColumnInfo, ...],
) -> ModelExecutionResult:
    """Staged table lifecycle: CTAS staging, type enforce, audit, promote."""

    entry: ModelPlanEntry = context.entry
    adapter: BaseAdapter = context.adapter
    connection: Any = context.connection
    target_qualified: str = targets.target_qualified
    staging_qualified: str = targets.staging_qualified
    warnings: list[str] = state.warnings
    audit_results: list[AuditExecutionResult] = state.audit_results
    statement_recorder: StatementRecorder = state.statement_recorder
    try:
        with diagnostics_context(
            sqlbuild_phase="materialize", sqlbuild_action_name="create_staging"
        ):
            reuse_origin_fingerprint: Fingerprint | None = create_staging_relation(
                context=context,
                staging_qualified=staging_qualified,
                resolved_sql=state.resolved_sql,
                statement_recorder=statement_recorder,
            )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.STAGING,
            error=exc,
            staging_relation=staging_qualified,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=state.hook_results,
        )

    staging_failure: ModelExecutionResult | None = finish_staging(
        context=context, targets=targets, state=state, declared_columns=declared_columns
    )
    if staging_failure is not None:
        return staging_failure

    try:
        with diagnostics_context(
            sqlbuild_phase="contract", sqlbuild_action_name="validate_staging"
        ):
            staging_columns: tuple[ColumnInfo, ...] = (
                ()
                if not entry.contract_enforced
                else inspect_runtime_relation_schema(
                    adapter=adapter,
                    connection=connection,
                    database=targets.target_database,
                    schema=targets.target_schema,
                    name=targets.staging_table,
                )
            )
            validate_runtime_contract(
                entry=entry,
                actual_columns=staging_columns,
                dialect=adapter.sql_analysis_dialect_name,
                declared_dialect=context.contract_dialect,
                bare_text_type=adapter.stored_bare_text_type,
            )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.CONTRACT,
            error=exc,
            staging_relation=staging_qualified,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=state.hook_results,
        )

    if isinstance(
        first_build_notes := first_build_window_refusal(
            context=context,
            built=(staging_qualified, targets.staging_table),
            promoted=False,
            state=state,
        ),
        ModelExecutionResult,
    ):
        return first_build_notes

    final_audit_run: FinalAuditRun = run_final_model_audits(
        relation_overrides={entry.name: staging_qualified},
        model_audits=context.model_audits,
        reuse_origin_fingerprint=reuse_origin_fingerprint,
        adapter=adapter,
        connection=connection,
        model_locations=context.model_locations,
        seed_locations=context.seed_locations,
        source_map=context.source_map,
    )
    audit_results.extend(final_audit_run.results)

    if final_audit_run.has_error:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.AUDIT,
            error=audit_failure_message(
                audit_results=final_audit_run.results, consequence=TABLE_NOT_REPLACED
            ),
            staging_relation=staging_qualified,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
        )

    try:
        with diagnostics_context(sqlbuild_phase="promote", sqlbuild_action_name="check_existing"):
            _ = promote_relation_to_destination(
                adapter=adapter,
                connection=connection,
                origin_relation=staging_qualified,
                destination_relation=target_qualified,
                destination_database=targets.target_database,
                destination_schema=targets.target_schema,
                destination_name=targets.target_table,
                statement_recorder=statement_recorder,
                bound_views=context.bound_views,
            )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.PROMOTION,
            error=exc,
            staging_relation=staging_qualified,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
        )
    if (
        comments_failure := promoted_comments_failure(context=context, targets=targets, state=state)
    ) is not None:
        return comments_failure

    warnings.extend(
        apply_model_declared_keys(
            context=context,
            relation=target_qualified,
            audited_before_visible=True,
            statement_recorder=statement_recorder,
        )
    )
    post_hook_outcome: PostHookPhaseOutcome = run_post_hook_phase(
        context=context,
        warnings=warnings,
        audit_results=audit_results,
        hook_results=state.hook_results,
        statement_recorder=statement_recorder,
        promoted_relation=target_qualified,
    )
    if post_hook_outcome.failure is not None:
        return post_hook_outcome.failure
    if post_hook_outcome.skipped:
        return build_skipped_result(
            entry=entry,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=state.hook_results,
            promoted_relation=target_qualified,
        )

    return finish_table_lifecycle(
        context=context, targets=targets, state=state, notes=first_build_notes
    )


def _immediate_lifecycle(
    *,
    context: ModelMaterializationContext,
    targets: TableTargets,
    state: TableLifecycleState,
    declared_columns: tuple[ColumnInfo, ...],
) -> ModelExecutionResult:
    """Immediate table lifecycle: CTAS target, audit after; a live incremental rebuild stages."""

    entry: ModelPlanEntry = context.entry
    adapter: BaseAdapter = context.adapter
    connection: Any = context.connection
    target_qualified: str = targets.target_qualified
    warnings: list[str] = state.warnings
    audit_results: list[AuditExecutionResult] = state.audit_results
    statement_recorder: StatementRecorder = state.statement_recorder
    hook_results: list[HookExecutionResult] = state.hook_results
    reuse_origin_fingerprint: Fingerprint | None = None
    staged_reason: str | None = (
        "type enforcement requires staged promotion mode for runtime column inspection"
        if entry.type_enforcement and declared_columns
        else "nullable false columns need staged promotion mode to refuse NULLs before writing"
        if entry.not_null_columns
        else "cursor_format requires staged promotion to check cursor values before writing"
        if entry.cursor_format
        else None
    )
    if staged_reason is not None:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.TYPE_ENFORCEMENT,
            error=(
                f"model '{entry.name}': {staged_reason}, and [settings] table_promotion_mode "
                'is not "staged"; '
                + setting_help(
                    purpose="to inspect columns before promotion",
                    file_name=PROJECT_CONFIG_FILENAME,
                    section=SETTINGS_SECTION,
                    key=TABLE_PROMOTION_MODE_SETTING_KEY,
                    value=STAGED_PROMOTION_MODE,
                )
            ),
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
        )

    try:
        rebuilds_live_incremental: bool = (
            entry.materialization_type == MaterializationType.INCREMENTAL
            and cached_relation_exists(
                adapter=adapter,
                connection=connection,
                database=targets.target_database,
                schema=targets.target_schema,
                name=targets.target_table,
            )
        )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.STAGING,
            error=exc,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
        )
    if rebuilds_live_incremental:
        # The first-build checks can refuse these rows, and the live table holds rows that a
        # refusal must not lose, so they are checked and audited before the table is replaced.
        return _staged_lifecycle(
            context=context, targets=targets, state=state, declared_columns=declared_columns
        )

    try:
        with diagnostics_context(sqlbuild_phase="materialize", sqlbuild_action_name="create_table"):
            kept_grants: tuple[RelationGrant, ...] = kept_table_grants(
                adapter=adapter,
                connection=connection,
                live=(targets.target_database, targets.target_schema, targets.target_table),
            )
            adapter.create_table_as(
                connection=connection,
                destination=target_qualified,
                sql=state.resolved_sql,
                config=model_table_config(entry),
                statement_recorder=statement_recorder,
            )
            _ = apply_kept_grants(
                adapter=adapter,
                connection=connection,
                grants=kept_grants,
                replacement=target_qualified,
                name=targets.target_table,
                outcome="The table was rebuilt in place and may now belong to the build's role.",
                statement_recorder=statement_recorder,
            )
        write_model_comments(
            context=context,
            name=targets.target_table,
            is_view=False,
            created=True,
            statement_recorder=statement_recorder,
        )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.STAGING,
            error=exc,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
        )

    if isinstance(
        first_build_notes := first_build_window_refusal(
            context=context,
            built=(target_qualified, targets.target_table),
            promoted=True,
            state=state,
        ),
        ModelExecutionResult,
    ):
        return first_build_notes

    immediate_audit_run: FinalAuditRun = run_final_model_audits(
        relation_overrides=None,
        model_audits=context.model_audits,
        reuse_origin_fingerprint=reuse_origin_fingerprint,
        adapter=adapter,
        connection=connection,
        model_locations=context.model_locations,
        seed_locations=context.seed_locations,
        source_map=context.source_map,
    )
    audit_results.extend(immediate_audit_run.results)

    if immediate_audit_run.has_error:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.AUDIT,
            error=audit_failure_message(
                audit_results=immediate_audit_run.results,
                consequence=TABLE_ALREADY_REPLACED,
            ),
            promoted_relation=target_qualified,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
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
        promoted_relation=target_qualified,
    )
    if post_hook_outcome.failure is not None:
        return post_hook_outcome.failure
    if post_hook_outcome.skipped:
        return build_skipped_result(
            entry=entry,
            warnings=warnings,
            audit_results=audit_results,
            statement_recorder=statement_recorder,
            hook_results=hook_results,
            promoted_relation=target_qualified,
        )

    return finish_table_lifecycle(
        context=context, targets=targets, state=state, notes=first_build_notes
    )
