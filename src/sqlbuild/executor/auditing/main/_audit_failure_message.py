"""Failure text for audits that block a model or seed."""

from __future__ import annotations

from collections.abc import Sequence

from sqlbuild.compiler.auditing.types import AuditEvaluationMode
from sqlbuild.executor.auditing.models import AuditExecutionResult


def audit_failure_message(
    *, audit_results: Sequence[AuditExecutionResult], consequence: str
) -> str:
    """Name each blocking audit with what it found, then what happened to the target."""

    findings: list[str] = []
    result: AuditExecutionResult
    for result in audit_results:
        if not result.blocks:
            continue
        name: str = (
            f"{result.audit_name} ({result.attached_column_name})"
            if result.attached_column_name
            else result.audit_name
        )
        if result.execution_error is not None:
            findings.append(f"{name} could not run")
        elif (
            result.evaluation_mode == AuditEvaluationMode.MEASUREMENT
            and result.measured_value is not None
        ):
            findings.append(f"{name} measured {result.measured_value:g}")
        else:
            label: str = "row" if result.row_count == 1 else "rows"
            findings.append(f"{name} found {result.row_count} {label}")
    return f"{', '.join(findings)}, severity error; {consequence}"
