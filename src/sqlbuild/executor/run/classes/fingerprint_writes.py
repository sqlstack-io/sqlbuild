"""The fingerprint tables and held rows one build writes through."""

from __future__ import annotations

import json
import threading
from collections.abc import Iterator
from contextlib import contextmanager

from sqlbuild._native import AUDIT_GATE_METADATA_KEY, Fingerprint
from sqlbuild.executor.run.types import FingerprintRowsWriter, FingerprintTableLocation

_AUDIT_GATE_RUN_KEY: str = "run_id"


class FingerprintWrites:
    """Set up each fingerprint table once per build, and hold unchanged rows for one write."""

    def __init__(self) -> None:
        self._lock: threading.Lock = threading.Lock()
        self._ready: set[FingerprintTableLocation] = set()
        self._setup_locks: dict[FingerprintTableLocation, threading.Lock] = {}
        self._held: dict[FingerprintTableLocation, list[Fingerprint]] = {}

    def holds(
        self,
        *,
        location: FingerprintTableLocation,
        previous: Fingerprint | None,
        current: Fingerprint,
    ) -> bool:
        """Hold ``current`` for the end of the build when only its time and run differ."""

        if previous is None or not self.same_row(previous=previous, current=current):
            return False
        with self._lock:
            self._held.setdefault(location, []).append(current)
        return True

    @staticmethod
    def same_row(*, previous: Fingerprint, current: Fingerprint) -> bool:
        """Whether ``current`` records what ``previous`` did, apart from its time and run."""

        return _identity(previous) == _identity(current)

    @contextmanager
    def setting_up(self, *, location: FingerprintTableLocation) -> Iterator[bool]:
        """Yield whether to set up the table; only setup holds the lock, never a later insert."""

        with self._lock:
            ready: bool = location in self._ready
            setup_lock: threading.Lock = self._setup_locks.setdefault(location, threading.Lock())
        if ready:
            yield False
            return
        with setup_lock:
            with self._lock:
                requested: bool = location not in self._ready
            if requested:
                yield True
                return
        yield False

    def written(self, *, location: FingerprintTableLocation) -> None:
        """Note that the table at ``location`` exists for later writes."""

        with self._lock:
            self._ready.add(location)

    def flush(self, *, write: FingerprintRowsWriter) -> tuple[int, str] | None:
        """Write every held row; the count of rows not written and the first error, if any."""

        with self._lock:
            held: dict[FingerprintTableLocation, list[Fingerprint]] = self._held
            self._held = {}
        unwritten: int = 0
        first_error: str | None = None
        location: FingerprintTableLocation
        for location in sorted(held, key=lambda location: (location[0] or "", location[1])):
            rows: tuple[Fingerprint, ...] = tuple(held[location])
            try:
                write(location=location, rows=rows)
            except Exception as error:
                unwritten += len(rows)
                first_error = first_error or str(error) or type(error).__name__
        if first_error is None:
            return None
        return unwritten, first_error


def _identity(fingerprint: Fingerprint) -> tuple[object, ...]:
    """Everything a fingerprint row records except when and by which run it was written."""

    return (
        fingerprint.node_type,
        fingerprint.node_name,
        fingerprint.target_database,
        fingerprint.target_schema,
        fingerprint.target_name,
        fingerprint.definition_hash,
        fingerprint.version_hash,
        fingerprint.schema_fingerprint,
        fingerprint.definition,
        _metadata_identity(fingerprint.metadata_json),
    )


def _metadata_identity(metadata_json: str) -> object:
    """Metadata without the audit gate's run reference; unparseable metadata compares as text."""

    try:
        metadata: object = json.loads(metadata_json)
    except json.JSONDecodeError:
        return metadata_json
    if isinstance(metadata, dict):
        gate: object = metadata.get(AUDIT_GATE_METADATA_KEY)
        if isinstance(gate, dict):
            metadata = {
                **metadata,
                AUDIT_GATE_METADATA_KEY: {
                    key: value for key, value in gate.items() if key != _AUDIT_GATE_RUN_KEY
                },
            }
    return json.dumps(metadata, sort_keys=True)
