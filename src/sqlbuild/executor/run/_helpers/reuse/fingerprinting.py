"""Fingerprint write for model materialization lifecycle."""

from __future__ import annotations

import hashlib
from contextlib import AbstractContextManager, nullcontext
from datetime import UTC, datetime, timedelta
from typing import Any

from sqlbuild._native import (
    NODE_TYPE_MODEL,
    AuditPlanEntry,
    Fingerprint,
    ModelPlanEntry,
    compute_query_hash,
    write_fingerprint,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.auditing.models import AuditExecutionResult
from sqlbuild.executor.run._helpers.reuse.fingerprint_metadata import (
    model_fingerprint_metadata_with_audit_gate,
    model_fingerprint_metadata_with_migration_fingerprint,
)
from sqlbuild.executor.run.classes.fingerprint_writes import (
    FingerprintTableLocation,
    FingerprintWrites,
)
from sqlbuild.executor.run.exceptions import FingerprintWriteError

# Re-recording a fingerprint orders it right after the row it replaces, so any later build, which
# writes the current time, still outranks its older definition. The server's incremental sync reads
# only recent timestamps, so the row reaches its synced copy at the next full sync.
_RERECORDED_AFTER: timedelta = timedelta(microseconds=1)


def write_model_fingerprint(
    *,
    entry: ModelPlanEntry,
    adapter: BaseAdapter,
    connection: Any,
    run_id: str,
    query_change_tracking: bool,
    model_audits: tuple[AuditPlanEntry, ...] = (),
    audit_results: tuple[AuditExecutionResult, ...] = (),
    fingerprint_writes: FingerprintWrites | None = None,
) -> tuple[str, ...]:
    """Write the model's fingerprint, or hold an unchanged one; raise when the write fails."""

    if not query_change_tracking:
        return ()
    target_schema: str | None = entry.destination.schema
    if target_schema is None:
        return (
            "fingerprint write skipped for "
            f"'{entry.name}': target schema is missing while query_change_tracking is enabled",
        )
    try:
        schema_fp: str = hashlib.sha256(b"").hexdigest()
        definition_hash: str = entry.fingerprint_definition_hash or compute_query_hash(
            query_sql=entry.fingerprint_query_sql, dialect=adapter.sql_analysis_dialect()
        )
        metadata_json: str = model_fingerprint_metadata_with_audit_gate(
            metadata_json=entry.fingerprint_metadata_json,
            model_audits=model_audits,
            audit_results=audit_results,
            run_id=run_id,
        )
        metadata_json = model_fingerprint_metadata_with_migration_fingerprint(
            metadata_json=metadata_json, migration_fingerprint=entry.migration_fingerprint
        )
        fingerprint: Fingerprint = Fingerprint(
            node_type=NODE_TYPE_MODEL,
            node_name=entry.name,
            target_database=entry.destination.database,
            target_schema=entry.destination.schema,
            target_name=entry.destination.name,
            run_id=run_id,
            definition_hash=definition_hash,
            version_hash=entry.fingerprint_version_hash or definition_hash,
            schema_fingerprint=schema_fp,
            definition=entry.fingerprint_query_sql,
            metadata_json=metadata_json,
            ts=datetime.now(tz=UTC),
        )
        location: FingerprintTableLocation = (entry.destination.database, target_schema)
        if fingerprint_writes is not None and fingerprint_writes.holds(
            location=location, previous=entry.previous_fingerprint, current=fingerprint
        ):
            return ()
        _write_row(
            adapter=adapter,
            connection=connection,
            location=location,
            fingerprint=fingerprint,
            fingerprint_writes=fingerprint_writes,
        )
    except Exception as exc:
        raise FingerprintWriteError(kind="model", name=entry.name, error=exc) from exc
    return ()


def write_audit_gate_fingerprint(
    *,
    entry: ModelPlanEntry,
    adapter: BaseAdapter,
    connection: Any,
    run_id: str,
    query_change_tracking: bool,
    model_audits: tuple[AuditPlanEntry, ...] = (),
    audit_results: tuple[AuditExecutionResult, ...] = (),
    fingerprint_writes: FingerprintWrites | None = None,
) -> tuple[str, ...]:
    """Re-record the last fingerprint with this run's audits, leaving what it built unchanged."""

    previous: Fingerprint | None = entry.previous_fingerprint
    schema: str | None = entry.destination.schema
    if (
        not query_change_tracking
        or not model_audits
        or previous is None
        or schema is None
        or (previous.target_database, previous.target_schema, previous.target_name)
        != (entry.destination.database, schema, entry.destination.name)
    ):
        return ()
    try:
        fingerprint: Fingerprint = Fingerprint(
            node_type=previous.node_type,
            node_name=previous.node_name,
            target_database=previous.target_database,
            target_schema=previous.target_schema,
            target_name=previous.target_name,
            run_id=run_id,
            definition_hash=previous.definition_hash,
            version_hash=previous.version_hash,
            schema_fingerprint=previous.schema_fingerprint,
            definition=previous.definition,
            metadata_json=model_fingerprint_metadata_with_audit_gate(
                metadata_json=previous.metadata_json,
                model_audits=model_audits,
                audit_results=audit_results,
                run_id=run_id,
            ),
            ts=previous.ts + _RERECORDED_AFTER,
        )
        if FingerprintWrites.same_row(previous, fingerprint):
            return ()
        _write_row(
            adapter=adapter,
            connection=connection,
            location=(entry.destination.database, schema),
            fingerprint=fingerprint,
            fingerprint_writes=fingerprint_writes,
        )
    except Exception as exc:
        raise FingerprintWriteError(kind="model", name=entry.name, error=exc) from exc
    return ()


def _write_row(
    *,
    adapter: BaseAdapter,
    connection: Any,
    location: FingerprintTableLocation,
    fingerprint: Fingerprint,
    fingerprint_writes: FingerprintWrites | None,
) -> None:
    """Append ``fingerprint`` at ``location``, setting the table up once per build."""

    setting_up: AbstractContextManager[bool] = (
        nullcontext(True)
        if fingerprint_writes is None
        else fingerprint_writes.setting_up(location=location)
    )
    with setting_up as requested_setup:
        execute_fn: Any = adapter.execute
        _ = write_fingerprint(
            ensure_table=requested_setup,
            connection=connection,
            execute=execute_fn,
            database=location[0],
            schema=location[1],
            fingerprint=fingerprint,
            render_qualified_name=adapter.render_qualified_name,
            render_framework_type=adapter.render_framework_type,
            read_columns=adapter.get_columns,
            render_add_columns=adapter.render_add_columns,
            render_create_table_sql=adapter.render_create_fingerprint_table_sql,
            render_create_index_sqls=adapter.render_create_fingerprint_index_sqls,
        )
        if fingerprint_writes is not None:
            fingerprint_writes.written(location=location)
