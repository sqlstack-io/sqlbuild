"""Fingerprints and row writers for the fingerprint-writes tests."""

from __future__ import annotations

from datetime import datetime

from sqlbuild._native import Fingerprint
from sqlbuild.executor.run.types import FingerprintRowsWriter, FingerprintTableLocation


def model_fingerprint(*, schema: str, name: str, run_id: str) -> Fingerprint:
    """A model's fingerprint in ``schema``; only ``run_id`` varies between builds."""

    return Fingerprint(
        node_type="model",
        node_name=name,
        target_database="analytics",
        target_schema=schema,
        target_name=name,
        run_id=run_id,
        definition_hash="definition_hash",
        version_hash="version_hash",
        schema_fingerprint="schema_hash",
        definition="SELECT 1",
        metadata_json="{}",
        ts=datetime(2026, 1, 1, 12, 0, 0),
    )


def recording_writer(written: list[tuple[str, tuple[str, ...]]]) -> FingerprintRowsWriter:
    """A writer that records each schema and the node names it wrote."""

    def write(*, location: FingerprintTableLocation, rows: tuple[Fingerprint, ...]) -> None:
        written.append((location[1], tuple(row.node_name for row in rows)))

    return write


def failing_writer(_written: list[tuple[str, tuple[str, ...]]]) -> FingerprintRowsWriter:
    """A writer whose every table is read-only."""

    def write(*, location: FingerprintTableLocation, rows: tuple[Fingerprint, ...]) -> None:
        raise RuntimeError(f"{location[1]} is read-only ({len(rows)} rows)")

    return write
