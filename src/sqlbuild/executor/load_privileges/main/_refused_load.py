"""A load node's failed result when its identity can't write its destination: nothing runs."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import PlanWarning
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.scheduling.main._failed_result import failed_result


def refused_load(*, refusal: PlanWarning, **fields: Any) -> LoadExecutionResult:
    """A load's result failed with the plan's refusal: its message and help, under its code."""

    return failed_result(
        LoadExecutionResult,
        reason=f"{refusal.message}\n{refusal.help}" if refusal.help else refusal.message,
        code=refusal.code,
        rows_affected=0,
        **fields,
    )
