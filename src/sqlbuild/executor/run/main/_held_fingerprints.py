"""End-of-build write of the fingerprints held for models rebuilt unchanged."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import Fingerprint, write_fingerprints
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.run.classes.fingerprint_writes import FingerprintWrites
from sqlbuild.executor.run.types import FingerprintTableLocation


def write_held_fingerprints(
    *, fingerprint_writes: FingerprintWrites, adapter: BaseAdapter, connection: Any
) -> tuple[int, str] | None:
    """Write the rows held for models rebuilt unchanged; the count and error if any failed."""

    def write(*, location: FingerprintTableLocation, rows: tuple[Fingerprint, ...]) -> None:
        write_fingerprints(
            connection=connection,
            execute=adapter.execute,
            database=location[0],
            schema=location[1],
            fingerprints=rows,
            render_qualified_name=adapter.render_qualified_name,
            render_framework_type=adapter.render_framework_type,
            read_columns=adapter.get_columns,
            render_add_columns=adapter.render_add_columns,
            render_create_table_sql=adapter.render_create_fingerprint_table_sql,
            render_create_index_sqls=adapter.render_create_fingerprint_index_sqls,
        )

    return fingerprint_writes.flush(write=write)
