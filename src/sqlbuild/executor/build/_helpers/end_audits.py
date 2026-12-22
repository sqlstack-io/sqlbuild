"""Execution of audits scheduled outside a model lifecycle: seed audits and end audits."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import (
    AuditPlanEntry,
    CompiledRelationLocation,
    NativeProgressProjector,
    SourceEntry,
    audit_resource_id,
    current_native_progress_projector,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.compiler.auditing.types import AuditOutcome, AuditRunScope
from sqlbuild.executor.auditing.main._execute_reporting_errors import (
    execute_audit_reporting_errors,
)
from sqlbuild.executor.auditing.main._record_audit_progress_outcome import (
    record_audit_progress_outcome,
)
from sqlbuild.executor.auditing.main.publish_completed_audit_results import (
    publish_completed_audit_results,
)
from sqlbuild.executor.auditing.models import AuditExecutionResult
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)


def run_end_audits(
    *,
    end_audits: tuple[AuditPlanEntry, ...],
    adapter: BaseAdapter,
    connection: Any,
    model_locations: dict[str, CompiledRelationLocation],
    seed_locations: dict[str, CompiledRelationLocation],
    source_map: dict[str, SourceEntry],
    run_id: str,
    quality_scope: str = "end",
    relation_overrides: dict[str, str] | None = None,
) -> tuple[AuditExecutionResult, ...]:
    """Execute audits in order, reading `relation_overrides` relations in place of their names."""

    results: list[AuditExecutionResult] = []
    audit: AuditPlanEntry
    for audit in end_audits:
        with ResourceAttemptLifecycle(
            resource_id=audit_resource_id(
                audit_name=audit.name,
                attachment_kind=audit.attachment_kind,
                attached_target_kind=audit.attached_target_kind,
                attached_target_name=audit.attached_target_name,
                attached_column_name=audit.attached_column_name,
            ),
            resource_kind="audit",
            resource_name=audit.name,
            run_id=run_id,
        ) as lifecycle:
            result: AuditExecutionResult = execute_audit_reporting_errors(
                audit=audit,
                adapter=adapter,
                connection=connection,
                model_locations=model_locations,
                seed_locations=seed_locations,
                source_map=source_map,
                run_scope_phase=AuditRunScope.FINAL,
                quality_scope=quality_scope,
                relation_overrides=relation_overrides,
            )
            record_audit_progress_outcome(
                resource_attempt_id=lifecycle.resource_attempt_id, result=result
            )
            if result.outcome == AuditOutcome.ERROR:
                lifecycle.failed()
        results.append(result)
        publish_completed_audit_results((result,))
    return tuple(results)


def skipped_end_audit(
    *, audit: AuditPlanEntry, not_run: bool, skip_reason: str, run_id: str
) -> AuditExecutionResult:
    """NOT_RUN when the target lacks a read of an end-of-build audit; SKIPPED when unbuilt."""

    result: AuditExecutionResult = AuditExecutionResult(
        audit_name=audit.name,
        audit_definition_name=audit.definition_name,
        attachment_kind=audit.attachment_kind,
        severity=audit.severity,
        outcome=AuditOutcome.NOT_RUN if not_run else AuditOutcome.SKIPPED,
        row_count=0,
        executed_sql=audit.resolved_sql if not_run else "",
        attached_target_kind=audit.attached_target_kind,
        attached_target_name=audit.attached_target_name,
        attached_column_name=audit.attached_column_name,
        audit_description=audit.description,
        audit_meta=audit.meta,
        skip_reason=skip_reason,
    )
    projector: NativeProgressProjector | None = current_native_progress_projector()
    if not_run and projector is not None:
        projector.expect_no_start(resource_name=audit.name)
    with ResourceAttemptLifecycle(
        resource_id=audit_resource_id(
            audit_name=audit.name,
            attachment_kind=audit.attachment_kind,
            attached_target_kind=audit.attached_target_kind,
            attached_target_name=audit.attached_target_name,
            attached_column_name=audit.attached_column_name,
        ),
        resource_kind="audit",
        resource_name=audit.name,
        run_id=run_id,
    ) as lifecycle:
        record_audit_progress_outcome(
            resource_attempt_id=lifecycle.resource_attempt_id, result=result
        )
        if not not_run:
            lifecycle.skipped(skip_code="scheduler")
    return result
