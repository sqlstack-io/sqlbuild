"""Named in-memory DuckDB databases, kept open for the life of the process."""

from __future__ import annotations

import re
import threading
from functools import cache
from typing import Any

from sqlbuild.adapter.contract.constants import (
    DUCKDB_CATALOG_PROBE_SQL,
    DUCKDB_INVALIDATED_PATTERN,
)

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


def reattach_invalidated(*, raw_connection: Any, attach_sqls: dict[str, str]) -> None:
    """Re-attach each attachment a failed checkpoint invalidated, so later connections work."""

    import duckdb

    if not attach_sqls:
        return
    with _LOCK:
        for _ in attach_sqls:
            try:
                _ = raw_connection.execute(DUCKDB_CATALOG_PROBE_SQL).fetchall()
                return
            except duckdb.IOException as error:
                invalidated: re.Match[str] | None = re.search(
                    DUCKDB_INVALIDATED_PATTERN, str(error)
                )
                if invalidated is None or invalidated.group(1) not in attach_sqls:
                    raise
                _ = raw_connection.execute(f"DETACH {invalidated.group(1)}")
                _ = raw_connection.execute(attach_sqls[invalidated.group(1)])
        _ = raw_connection.execute(DUCKDB_CATALOG_PROBE_SQL).fetchall()
