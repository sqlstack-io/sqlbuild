"""Seed execution."""

from __future__ import annotations

import time
from collections.abc import Callable
from typing import Any

from sqlbuild._native import SeedPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationComments
from sqlbuild.adapter.contract.types import TablePromotionMode
from sqlbuild.executor.auditing.main._audit_failure_message import audit_failure_message
from sqlbuild.executor.auditing.models import AuditExecutionResult
from sqlbuild.executor.build.models import SeedExecutionResult
from sqlbuild.executor.run._helpers.execution.promotion import promote_relation_to_destination
from sqlbuild.executor.run._helpers.execution.table_targets import resolve_table_targets
from sqlbuild.executor.run.classes.fingerprint_writes import FingerprintWrites
from sqlbuild.executor.run.constants import (
    RUN_AUDIT_FAILED_CODE,
    RUN_PROMOTION_FAILED_CODE,
    STAGING_KEPT,
    TABLE_ALREADY_REPLACED,
    TABLE_NOT_REPLACED,
)
from sqlbuild.executor.run.exceptions import FingerprintWriteError
from sqlbuild.executor.run.main._matched_column_comments import matched_column_comments
from sqlbuild.executor.run.models import TableTargets
from sqlbuild.executor.run.types import ExecutionPhase
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.executor.seed._helpers.fingerprinting import write_seed_fingerprint
from sqlbuild.executor.seed.constants import SEED_LOAD_FAILED_CODE

type SeedAudits = Callable[[dict[str, str] | None], tuple[AuditExecutionResult, ...]]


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
    targets: TableTargets = resolve_table_targets(
        adapter=adapter, destination=seed_entry.destination
    )
    staged: bool = promotion_mode == TablePromotionMode.STAGED

    def failed(**fields: Any) -> SeedExecutionResult:
        return failed_result(
            SeedExecutionResult,
            seed_name=seed_entry.name,
            duration_ms=int((time.monotonic() - start) * 1000),
            lifecycle_events=statement_recorder.snapshot(),
            **fields,
        )

    def audit_failure(
        overrides: dict[str, str] | None, consequence: str, warnings: tuple[str, ...] = ()
    ) -> SeedExecutionResult | None:
        results: tuple[AuditExecutionResult, ...] = () if audits is None else audits(overrides)
        if not any(audit.blocks for audit in results):
            return None
        if overrides is not None:
            statement_recorder.log(message=f"{STAGING_KEPT}: {targets.staging_qualified}")
        return failed(
            reason=audit_failure_message(audit_results=results, consequence=consequence),
            code=RUN_AUDIT_FAILED_CODE,
            phase=ExecutionPhase.AUDIT,
            warning_messages=warnings,
        )

    try:
        if not schema_prepared:
            adapter.ensure_schema(
                connection=connection,
                database=seed_entry.destination.database,
                schema=seed_entry.destination.schema,
                statement_recorder=statement_recorder,
            )
        adapter.load_seed(
            connection=connection,
            destination=targets.staging_qualified if staged else targets.target_qualified,
            file_path=seed_entry.file_path,
            columns=seed_entry.columns,
            csv_settings=seed_entry.csv_settings,
            replace=True,
            statement_recorder=statement_recorder,
        )
    except Exception as exc:
        return failed(error=exc, code=SEED_LOAD_FAILED_CODE)
    if staged:
        refused: SeedExecutionResult | None = audit_failure(
            {seed_entry.name: targets.staging_qualified}, TABLE_NOT_REPLACED
        )
        if refused is not None:
            return refused
        try:
            promote_relation_to_destination(
                adapter=adapter,
                connection=connection,
                origin_relation=targets.staging_qualified,
                destination_relation=targets.target_qualified,
                destination_database=targets.target_database,
                destination_schema=targets.target_schema,
                destination_name=targets.target_table,
                statement_recorder=statement_recorder,
            )
        except Exception as exc:
            statement_recorder.log(message=f"{STAGING_KEPT}: {targets.staging_qualified}")
            return failed(error=exc, code=RUN_PROMOTION_FAILED_CODE, phase=ExecutionPhase.PROMOTION)
    try:
        if adapter.supports_warehouse_comments():
            adapter.write_relation_comments(
                connection=connection,
                database=seed_entry.destination.database,
                schema=seed_entry.destination.schema,
                name=seed_entry.destination.name,
                comments=RelationComments(
                    is_view=False,
                    table=seed_entry.table_comment,
                    columns=matched_column_comments(
                        comments=seed_entry.column_comments,
                        columns=tuple(column.name for column in seed_entry.columns),
                        live=False,
                        clears=False,
                    ),
                    clears=False,
                ),
                statement_recorder=statement_recorder,
            )
        warnings: tuple[str, ...] = write_seed_fingerprint(
            seed_entry=seed_entry,
            adapter=adapter,
            connection=connection,
            run_id=run_id,
            query_change_tracking=query_change_tracking,
            fingerprint_writes=fingerprint_writes,
        )
    except Exception as exc:
        return failed(
            error=exc,
            code=exc.code if isinstance(exc, FingerprintWriteError) else SEED_LOAD_FAILED_CODE,
            error_help=exc.help if isinstance(exc, FingerprintWriteError) else None,
        )
    if (
        not staged
        and (refused := audit_failure(None, TABLE_ALREADY_REPLACED, warnings)) is not None
    ):
        return refused
    return SeedExecutionResult(
        seed_name=seed_entry.name,
        status=ExecutionStatus.SUCCESS,
        duration_ms=int((time.monotonic() - start) * 1000),
        lifecycle_events=statement_recorder.snapshot(),
        warning_messages=warnings,
    )
