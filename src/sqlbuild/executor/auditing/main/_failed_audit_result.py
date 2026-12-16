"""The error result of an audit that a failure outside its own query stopped."""

from __future__ import annotations

from sqlbuild._native import AuditPlanEntry
from sqlbuild.compiler.auditing.types import AuditRunScope
from sqlbuild.executor.auditing._helpers.execution import failed_audit_result
from sqlbuild.executor.auditing.models import AuditExecutionResult


def stopped_audit_result(*, audit: AuditPlanEntry, error: Exception) -> AuditExecutionResult:
    """An error result for an end-of-build audit that `error` stopped before or around its query."""

    return failed_audit_result(audit=audit, error=error, run_scope_phase=AuditRunScope.FINAL)
