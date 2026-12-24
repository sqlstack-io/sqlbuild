"""Load a seed into its table, through a staging table its audits check first when staged."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import SeedPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationComments
from sqlbuild.executor.auditing.main._audit_failure_message import audit_failure_message
from sqlbuild.executor.run.classes.fingerprint_writes import FingerprintWrites
from sqlbuild.executor.run.constants import (
    RUN_AUDIT_FAILED_CODE,
    RUN_PROMOTION_FAILED_CODE,
    STAGING_KEPT,
    TABLE_NOT_REPLACED,
)
from sqlbuild.executor.run.exceptions import FingerprintWriteError
from sqlbuild.executor.run.main._matched_column_comments import matched_column_comments
from sqlbuild.executor.run.main._promote_table import promote_table
from sqlbuild.executor.run.main._table_targets import resolve_table_targets
from sqlbuild.executor.run.models import TableTargets
from sqlbuild.executor.run.types import ExecutionPhase
from sqlbuild.executor.seed._helpers.fingerprinting import write_seed_fingerprint
from sqlbuild.executor.seed._helpers.text_probe import refuse_seed_text_changes
from sqlbuild.executor.seed.constants import SEED_LOAD_FAILED_CODE
from sqlbuild.executor.seed.types import SeedAudits, SeedFailure


def load_seed_table(
    *,
    seed_entry: SeedPlanEntry,
    adapter: BaseAdapter,
    connection: Any,
    statement_recorder: StatementRecorder,
    schema_prepared: bool,
    staged_audits: SeedAudits | None,
) -> SeedFailure | None:
    """Load a seed, staged and promoted once `staged_audits` pass when given; None or a failure."""

    targets: TableTargets = resolve_table_targets(
        adapter=adapter, destination=seed_entry.destination
    )
    try:
        if not schema_prepared:
            adapter.ensure_schema(
                connection=connection,
                database=seed_entry.destination.database,
                schema=seed_entry.destination.schema,
                statement_recorder=statement_recorder,
            )
        refuse_seed_text_changes(
            seed_entry=seed_entry,
            adapter=adapter,
            connection=connection,
            targets=targets,
            statement_recorder=statement_recorder,
        )
        adapter.load_seed(
            connection=connection,
            destination=targets.target_qualified
            if staged_audits is None
            else targets.staging_qualified,
            file_path=seed_entry.file_path,
            columns=seed_entry.columns,
            csv_settings=seed_entry.csv_settings,
            replace=True,
            statement_recorder=statement_recorder,
        )
    except Exception as exc:
        return {"error": exc, "code": SEED_LOAD_FAILED_CODE}
    if staged_audits is None:
        return None
    failure: SeedFailure | None = audit_failure(
        results=staged_audits(overrides={seed_entry.name: targets.staging_qualified}),
        consequence=TABLE_NOT_REPLACED,
    )
    try:
        if failure is None:
            promote_table(
                adapter=adapter,
                connection=connection,
                targets=targets,
                statement_recorder=statement_recorder,
            )
    except Exception as exc:
        failure = {
            "error": exc,
            "code": RUN_PROMOTION_FAILED_CODE,
            "phase": ExecutionPhase.PROMOTION,
        }
    if failure is not None:
        statement_recorder.log(message=f"{STAGING_KEPT}: {targets.staging_qualified}")
    return failure


def audit_failure(*, results: tuple[Any, ...], consequence: str) -> SeedFailure | None:
    """The failure of a seed an error-severity audit in `results` blocks, if any."""

    if not any(audit.blocks for audit in results):
        return None
    return {
        "reason": audit_failure_message(audit_results=results, consequence=consequence),
        "code": RUN_AUDIT_FAILED_CODE,
        "phase": ExecutionPhase.AUDIT,
    }


def write_seed_metadata(
    *,
    seed_entry: SeedPlanEntry,
    adapter: BaseAdapter,
    connection: Any,
    statement_recorder: StatementRecorder,
    fingerprint: tuple[str, bool, FingerprintWrites | None],
) -> tuple[SeedFailure | None, tuple[str, ...]]:
    """Write a loaded seed's comments and fingerprint: a failure, or the fingerprint's warnings."""

    run_id, query_change_tracking, fingerprint_writes = fingerprint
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
    except FingerprintWriteError as exc:
        return {"error": exc, "code": exc.code, "error_help": exc.help}, ()
    except Exception as exc:
        return {"error": exc, "code": SEED_LOAD_FAILED_CODE, "error_help": None}, ()
    return None, warnings
