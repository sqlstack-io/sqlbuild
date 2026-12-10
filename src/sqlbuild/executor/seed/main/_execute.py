"""Seed execution."""

from __future__ import annotations

import time
from typing import Any

from sqlbuild._native import SeedPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationComments
from sqlbuild.adapter.relations.main.resolve_relation_location_qualified_name import (
    resolve_relation_location_qualified_name,
)
from sqlbuild.executor.build.models import SeedExecutionResult
from sqlbuild.executor.run.classes.fingerprint_writes import FingerprintWrites
from sqlbuild.executor.run.exceptions import FingerprintWriteError
from sqlbuild.executor.run.main._matched_column_comments import matched_column_comments
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.executor.seed._helpers.fingerprinting import write_seed_fingerprint
from sqlbuild.executor.seed.constants import SEED_LOAD_FAILED_CODE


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
) -> SeedExecutionResult:
    """Load one seed into the warehouse."""

    start: float = time.monotonic()
    target_qualified: str = resolve_relation_location_qualified_name(
        adapter=adapter, location=seed_entry.destination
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
            destination=target_qualified,
            file_path=seed_entry.file_path,
            columns=seed_entry.columns,
            csv_settings=seed_entry.csv_settings,
            replace=True,
            statement_recorder=statement_recorder,
        )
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
        return failed_result(
            SeedExecutionResult,
            error=exc,
            code=exc.code if isinstance(exc, FingerprintWriteError) else SEED_LOAD_FAILED_CODE,
            seed_name=seed_entry.name,
            duration_ms=int((time.monotonic() - start) * 1000),
            lifecycle_events=statement_recorder.snapshot(),
            error_help=exc.help if isinstance(exc, FingerprintWriteError) else None,
        )
    return SeedExecutionResult(
        seed_name=seed_entry.name,
        status=ExecutionStatus.SUCCESS,
        duration_ms=int((time.monotonic() - start) * 1000),
        lifecycle_events=statement_recorder.snapshot(),
        warning_messages=warnings,
    )
