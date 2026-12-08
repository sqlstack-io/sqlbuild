"""Named in-memory DuckDB databases, kept open for the life of the process."""

from __future__ import annotations

import re
import threading
from functools import cache
from typing import Any

from sqlbuild.adapter.contract.constants import DUCKDB_INVALIDATED_PATTERN

_LOCK: threading.Lock = threading.Lock()


@cache
def _process_memory_database(database: str) -> Any:
    """The root connection that keeps the named in-memory database open after others close."""

    import duckdb

    return duckdb.connect(database=database)


def process_memory_connection(database: str) -> Any:
    """A new connection to the process's one in-memory database called `database`."""

    with _LOCK:
        return _process_memory_database(database).cursor()


def reattach_invalidated(
    *, connection: Any, probe_and_attach_sqls: dict[str, tuple[str, str]]
) -> None:
    """Attach again each quoted name whose catalog read finds a failed checkpoint invalidated it."""

    import duckdb

    with _LOCK:
        for quoted_name, (probe_sql, attach_sql) in probe_and_attach_sqls.items():
            try:
                _ = connection.execute(probe_sql).fetchall()
            except duckdb.IOException as error:
                if re.search(DUCKDB_INVALIDATED_PATTERN, str(error)) is None:
                    raise
                _ = connection.execute(f"DETACH {quoted_name}")
                _ = connection.execute(attach_sql)
