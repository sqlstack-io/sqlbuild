"""Seed execution."""

from __future__ import annotations

import time
from typing import Any

from sqlbuild._native import SeedPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.types import TablePromotionMode
from sqlbuild.executor.build.models import SeedExecutionResult
from sqlbuild.executor.run.classes.fingerprint_writes import FingerprintWrites
from sqlbuild.executor.run.constants import TABLE_ALREADY_REPLACED
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.executor.seed._helpers.loading import (
    audit_failure,
    load_seed_table,
    write_seed_metadata,
)
from sqlbuild.executor.seed.types import SeedAudits, SeedFailure


def execute_seed(
    *,
    seed_entry: SeedPlanEntry,
    adapter: BaseAdapter,
    connection: Any,
    statement_recorder: StatementRecorder,
    run_id: str = "",
    query_change_tracking: bool = False,
    schema_prepared: bool = False,
    fingerprint_writes: FingerprintWrites | None = None,
    promotion_mode: TablePromotionMode = TablePromotionMode.IMMEDIATE,
    audits: SeedAudits | None = None,
) -> SeedExecutionResult:
    """Load one seed, staged beside its table and promoted as a table model is once audits pass."""

    start: float = time.monotonic()
    staged: bool = promotion_mode == TablePromotionMode.STAGED
    failure: SeedFailure | None = load_seed_table(
        seed_entry=seed_entry,
        adapter=adapter,
        connection=connection,
        statement_recorder=statement_recorder,
        schema_prepared=schema_prepared,
        staged_audits=audits if staged else None,
    )
    warnings: tuple[str, ...] = ()
    if failure is None:
        failure, warnings = write_seed_metadata(
            seed_entry=seed_entry,
            adapter=adapter,
            connection=connection,
            statement_recorder=statement_recorder,
            fingerprint=(run_id, query_change_tracking, fingerprint_writes),
        )
    if failure is None and not staged and audits is not None:
        failure = audit_failure(results=audits(overrides=None), consequence=TABLE_ALREADY_REPLACED)
    fields: dict[str, Any] = {
        "seed_name": seed_entry.name,
        "duration_ms": int((time.monotonic() - start) * 1000),
        "lifecycle_events": statement_recorder.snapshot(),
        "warning_messages": warnings,
    }
    if failure is not None:
        return failed_result(SeedExecutionResult, **fields, **failure)
    return SeedExecutionResult(status=ExecutionStatus.SUCCESS, **fields)
