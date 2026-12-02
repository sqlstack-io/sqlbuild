"""Custom materialization execution lifecycle."""

from __future__ import annotations

import logging
from collections.abc import Callable
from dataclasses import replace
from typing import Any, cast

from sqlbuild._native import (
    AuditPlanEntry,
    CompiledRelationLocation,
    ModelPlanEntry,
    PlanReason,
    SourceEntry,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import ColumnInfo, RelationInfo
from sqlbuild.adapter.relations.main.resolve_relation_location_qualified_name import (
    resolve_relation_location_qualified_name,
)
from sqlbuild.compiler.auditing.types import AuditRunScope
from sqlbuild.diagnostics.main.diagnostics_context import diagnostics_context
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.auditing.main._audit_failure_message import audit_failure_message
from sqlbuild.executor.auditing.main._execute import execute_audit
from sqlbuild.executor.auditing.models import AuditExecutionResult
from sqlbuild.executor.custom.models import (
    MaterializationContext,
    MaterializationResult,
)
from sqlbuild.executor.run._helpers.execution.final_audits import run_final_scope_audits
from sqlbuild.executor.run._helpers.execution.hook_phases import build_model_hook_run
from sqlbuild.executor.run._helpers.execution.hooks import execute_hooks
from sqlbuild.executor.run._helpers.execution.results import (
    build_failed_result,
    build_skipped_result,
)
from sqlbuild.executor.run._helpers.reuse.fingerprinting import write_model_fingerprint
from sqlbuild.executor.run.exceptions import FingerprintWriteError
from sqlbuild.executor.run.models import (
    CustomLifecyclePhaseOutcome,
    CustomLifecycleState,
    CustomMaterializationPhaseOutcome,
    CustomMaterializationSetup,
    FinalAuditRun,
    ModelExecutionResult,
    ModelMaterializationContext,
)
from sqlbuild.executor.run.types import ExecutionPhase, HookPhase
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.provider.main.runtime import _empty_provider_container, invoke_with_providers
from sqlbuild.runtime.observability.classes.operation_lifecycle import OperationLifecycle


def execute_custom_entry(
    *,
    context: ModelMaterializationContext,
    declared_columns: tuple[ColumnInfo, ...],
    materialize_fn: Callable[[MaterializationContext], MaterializationResult],
    target: str,
    effective_vars: dict[str, object],
    existing_relation: RelationInfo | None,
    on_progress: Callable[[str], None] | None = None,
) -> ModelExecutionResult:
    """Execute one model through the custom materialization lifecycle."""

    entry: ModelPlanEntry = context.entry
    adapter: BaseAdapter = context.adapter
    connection: Any = context.connection
    destination_database: str | None = entry.destination.database
    destination_schema: str | None = entry.destination.schema
    destination_qualified: str = resolve_relation_location_qualified_name(
        adapter=adapter, location=entry.destination
    )
    state: CustomLifecycleState = CustomLifecycleState(
        warnings=[],
        audit_results=[],
        hook_results=[],
        statement_recorder=StatementRecorder(),
    )

    if not context.schema_prepared:
        adapter.ensure_schema(
            connection=connection,
            database=destination_database,
            schema=destination_schema,
            statement_recorder=state.statement_recorder,
        )
    pre_hook_exit: ModelExecutionResult | None = _run_custom_pre_hooks(
        context=context,
        effective_vars=effective_vars,
        state=state,
    )
    if pre_hook_exit is not None:
        return pre_hook_exit
    setup: CustomMaterializationSetup = CustomMaterializationSetup(
        destination_qualified=destination_qualified,
        config=dict(entry.custom_config),
        placeholders=dict(entry.custom_placeholders),
    )
    materialization_outcome: CustomMaterializationPhaseOutcome = _run_custom_materialization(
        context=context,
        declared_columns=declared_columns,
        materialize_fn=materialize_fn,
        target=target,
        effective_vars=effective_vars,
        existing_relation=existing_relation,
        setup=setup,
        on_progress=on_progress,
        state=state,
    )
    if materialization_outcome.failure is not None:
        return materialization_outcome.failure
    materialization_result: MaterializationResult = cast(
        MaterializationResult, materialization_outcome.result
    )
    audit_outcome: CustomLifecyclePhaseOutcome = _run_custom_final_audits(
        context=context,
        materialization_result=materialization_result,
        state=state,
    )
    state = audit_outcome.state
    if audit_outcome.failure is not None:
        return audit_outcome.failure
    post_hook_exit: ModelExecutionResult | None = _run_custom_post_hooks(
        context=context,
        effective_vars=effective_vars,
        materialization_result=materialization_result,
        state=state,
    )
    if post_hook_exit is not None:
        return post_hook_exit
    return _complete_custom_materialization(
        context=context,
        materialization_result=materialization_result,
        state=state,
    )


def _run_custom_pre_hooks(
    *,
    context: ModelMaterializationContext,
    effective_vars: dict[str, object],
    state: CustomLifecycleState,
) -> ModelExecutionResult | None:
    entry: ModelPlanEntry = context.entry
    try:
        with diagnostics_context(sqlbuild_phase="pre_hook", sqlbuild_action_name="run"):
            pre_hook_skipped: bool = execute_hooks(
                connection=context.connection,
                adapter=context.adapter,
                hooks=entry.pre_hooks,
                phase=HookPhase.PRE_HOOKS,
                hook_functions=context.hook_functions,
                hook_results=state.hook_results,
                hook_run=build_model_hook_run(
                    context=context,
                    statement_recorder=state.statement_recorder,
                    warnings=state.warnings,
                    effective_vars=effective_vars,
                ),
            )
        if pre_hook_skipped:
            return build_skipped_result(
                entry=entry,
                warnings=state.warnings,
                audit_results=state.audit_results,
                statement_recorder=state.statement_recorder,
                hook_results=state.hook_results,
            )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.PRE_HOOK,
            error=exc,
            warnings=state.warnings,
            audit_results=state.audit_results,
            statement_recorder=state.statement_recorder,
            hook_results=state.hook_results,
        )
    return None


def _run_custom_materialization(
    *,
    context: ModelMaterializationContext,
    declared_columns: tuple[ColumnInfo, ...],
    materialize_fn: Callable[[MaterializationContext], MaterializationResult],
    target: str,
    effective_vars: dict[str, object],
    existing_relation: RelationInfo | None,
    setup: CustomMaterializationSetup,
    on_progress: Callable[[str], None] | None,
    state: CustomLifecycleState,
) -> CustomMaterializationPhaseOutcome:
    entry: ModelPlanEntry = context.entry
    run_audits_fn: Callable[[str], tuple[AuditExecutionResult, ...]] = _build_run_audits(
        model_audits=context.model_audits,
        adapter=context.adapter,
        connection=context.connection,
        model_locations=context.model_locations,
        seed_locations=context.seed_locations,
        source_map=context.source_map,
        model_name=entry.name,
    )
    materialization_context: MaterializationContext = MaterializationContext(
        adapter=context.adapter,
        connection=context.connection,
        destination=setup.destination_qualified,
        destination_database=entry.destination.database,
        destination_schema=entry.destination.schema,
        destination_name=entry.destination.name,
        sql=entry.resolved_sql,
        config=setup.config,
        placeholders=setup.placeholders,
        existing_relation=existing_relation,
        run_id=context.run_id,
        build_target=target,
        vars=effective_vars,
        unique_key=entry.unique_key,
        declared_columns=declared_columns,
        is_first_run=existing_relation is None,
        is_full_refresh=entry.reason == PlanReason.FULL_REFRESH,
        query_changed=reports_query_change(reason=entry.reason),
        schema_findings=entry.schema_findings,
        run_audits=run_audits_fn,
        on_progress=on_progress,
        logger=logging.getLogger(f"sqlbuild.materialization.{entry.name}"),
        statement_recorder=state.statement_recorder,
        providers=context.providers or _empty_provider_container(),
    )
    try:
        with diagnostics_context(sqlbuild_phase="materialize", sqlbuild_action_name="custom"):
            with OperationLifecycle(
                operation_kind="python_node", operation_name="python_materialization"
            ):
                result: object = invoke_with_providers(
                    function=materialize_fn,
                    context=materialization_context,
                    providers=context.providers,
                )
                if not isinstance(result, MaterializationResult):
                    raise ExecutorInputError(
                        "custom materialization must return MaterializationResult"
                    )
                materialization_result: MaterializationResult = result
    except Exception as exc:
        return CustomMaterializationPhaseOutcome(
            failure=build_failed_result(
                entry=entry,
                phase=ExecutionPhase.CUSTOM_MATERIALIZATION,
                error=exc,
                warnings=state.warnings,
                audit_results=state.audit_results,
                statement_recorder=state.statement_recorder,
            )
        )
    if materialization_result.failed:
        user_audit_results: list[AuditExecutionResult] = (
            list(materialization_result.audit_results)
            if materialization_result.audit_results is not None
            else []
        )
        return CustomMaterializationPhaseOutcome(
            failure=build_failed_result(
                entry=entry,
                phase=ExecutionPhase.CUSTOM_MATERIALIZATION,
                error=materialization_result.error or "custom materialization reported failure",
                warnings=state.warnings,
                audit_results=user_audit_results,
                statement_recorder=state.statement_recorder,
            )
        )
    return CustomMaterializationPhaseOutcome(result=materialization_result)


def _run_custom_final_audits(
    *,
    context: ModelMaterializationContext,
    materialization_result: MaterializationResult,
    state: CustomLifecycleState,
) -> CustomLifecyclePhaseOutcome:
    if materialization_result.audit_results is not None:
        return CustomLifecyclePhaseOutcome(
            state=replace(
                state,
                audit_results=[*state.audit_results, *materialization_result.audit_results],
            )
        )
    final_audit_run: FinalAuditRun = run_final_scope_audits(context=context)
    updated_state: CustomLifecycleState = replace(
        state,
        audit_results=[*state.audit_results, *final_audit_run.results],
    )
    if not final_audit_run.has_error:
        return CustomLifecyclePhaseOutcome(state=updated_state)
    _cleanup_relations(
        adapter=context.adapter,
        connection=context.connection,
        relations=materialization_result.cleanup_relations,
        keep=True,
        statement_recorder=updated_state.statement_recorder,
    )
    return CustomLifecyclePhaseOutcome(
        state=updated_state,
        failure=build_failed_result(
            entry=context.entry,
            phase=ExecutionPhase.AUDIT,
            error=audit_failure_message(
                audit_results=final_audit_run.results, consequence="relation already materialized"
            ),
            promoted_relation=materialization_result.relation,
            warnings=updated_state.warnings,
            audit_results=updated_state.audit_results,
            statement_recorder=updated_state.statement_recorder,
        ),
    )


def _run_custom_post_hooks(
    *,
    context: ModelMaterializationContext,
    effective_vars: dict[str, object],
    materialization_result: MaterializationResult,
    state: CustomLifecycleState,
) -> ModelExecutionResult | None:
    entry: ModelPlanEntry = context.entry
    try:
        with diagnostics_context(sqlbuild_phase="post_hook", sqlbuild_action_name="run"):
            post_hook_skipped: bool = execute_hooks(
                connection=context.connection,
                adapter=context.adapter,
                hooks=entry.post_hooks,
                phase=HookPhase.POST_HOOKS,
                hook_functions=context.hook_functions,
                hook_results=state.hook_results,
                hook_run=build_model_hook_run(
                    context=context,
                    statement_recorder=state.statement_recorder,
                    warnings=state.warnings,
                    effective_vars=effective_vars,
                ),
            )
        if post_hook_skipped:
            _cleanup_relations(
                adapter=context.adapter,
                connection=context.connection,
                relations=materialization_result.cleanup_relations,
                keep=False,
                statement_recorder=state.statement_recorder,
            )
            return build_skipped_result(
                entry=entry,
                warnings=state.warnings,
                audit_results=state.audit_results,
                statement_recorder=state.statement_recorder,
                hook_results=state.hook_results,
                promoted_relation=materialization_result.relation,
            )
    except Exception as exc:
        _cleanup_relations(
            adapter=context.adapter,
            connection=context.connection,
            relations=materialization_result.cleanup_relations,
            keep=True,
            statement_recorder=state.statement_recorder,
        )
        return build_failed_result(
            entry=entry,
            phase=ExecutionPhase.POST_HOOK,
            error=exc,
            promoted_relation=materialization_result.relation,
            warnings=state.warnings,
            audit_results=state.audit_results,
            statement_recorder=state.statement_recorder,
            hook_results=state.hook_results,
        )
    return None


def _complete_custom_materialization(
    *,
    context: ModelMaterializationContext,
    materialization_result: MaterializationResult,
    state: CustomLifecycleState,
) -> ModelExecutionResult:
    fingerprint_warnings: tuple[str, ...] = ()
    fingerprint_failure: FingerprintWriteError | None = None
    try:
        fingerprint_warnings = write_model_fingerprint(
            entry=context.entry,
            adapter=context.adapter,
            connection=context.connection,
            run_id=context.run_id,
            query_change_tracking=context.query_change_tracking,
            fingerprint_writes=context.fingerprint_writes,
            model_audits=context.model_audits,
            audit_results=tuple(state.audit_results),
        )
    except FingerprintWriteError as exc:
        fingerprint_failure = exc
    _cleanup_relations(
        adapter=context.adapter,
        connection=context.connection,
        relations=materialization_result.cleanup_relations,
        keep=False,
        statement_recorder=state.statement_recorder,
    )
    if fingerprint_failure is not None:
        return build_failed_result(
            entry=context.entry,
            phase=ExecutionPhase.FINGERPRINT,
            error=fingerprint_failure,
            promoted_relation=materialization_result.relation,
            warnings=state.warnings,
            audit_results=state.audit_results,
            statement_recorder=state.statement_recorder,
            hook_results=state.hook_results,
        )
    return ModelExecutionResult(
        model_name=context.entry.name,
        status=ExecutionStatus.SUCCESS,
        promoted_relation=materialization_result.relation,
        audit_results=tuple(state.audit_results),
        warning_messages=(*state.warnings, *fingerprint_warnings),
        lifecycle_events=state.statement_recorder.snapshot(),
        hook_results=tuple(state.hook_results),
    )


def _build_run_audits(
    *,
    model_audits: tuple[AuditPlanEntry, ...],
    adapter: BaseAdapter,
    connection: Any,
    model_locations: dict[str, CompiledRelationLocation],
    seed_locations: dict[str, CompiledRelationLocation],
    source_map: dict[str, SourceEntry],
    model_name: str,
) -> Callable[[str], tuple[AuditExecutionResult, ...]]:
    """Build the run_audits callable for the materialization context."""

    def run_audits(against: str) -> tuple[AuditExecutionResult, ...]:
        overrides: dict[str, str] = {model_name: against}
        results: list[AuditExecutionResult] = []
        audit: AuditPlanEntry
        for audit in model_audits:
            result: AuditExecutionResult = execute_audit(
                audit=audit,
                adapter=adapter,
                connection=connection,
                model_locations=model_locations,
                seed_locations=seed_locations,
                source_map=source_map,
                relation_overrides=overrides,
                run_scope_phase=AuditRunScope.FINAL,
                quality_scope="final",
            )
            results.append(result)
        return tuple(results)

    return run_audits


def _cleanup_relations(
    *,
    adapter: BaseAdapter,
    connection: Any,
    relations: tuple[str, ...],
    keep: bool,
    statement_recorder: StatementRecorder,
) -> None:
    """Drop cleanup relations on success, keep on failure."""

    if keep or not relations:
        return

    relation: str
    for relation in relations:
        try:
            adapter.drop(
                connection=connection,
                destination=relation,
                if_exists=True,
                statement_recorder=statement_recorder,
            )
        except Exception:
            pass


def reports_query_change(*, reason: PlanReason) -> bool:
    """Return whether a custom materialization sees its model's query as changed."""

    return reason in {PlanReason.QUERY_CHANGED, PlanReason.FUNCTION_CHANGED}
