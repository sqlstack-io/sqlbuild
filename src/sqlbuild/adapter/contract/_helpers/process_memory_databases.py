"""Named in-memory DuckDB databases, kept open for the life of the process."""

from __future__ import annotations

import threading
from functools import cache
from typing import Any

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
