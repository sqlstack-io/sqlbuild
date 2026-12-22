"""The SQLLoad runs in progress, whose statements run on connections SQLBuild doesn't track."""

from __future__ import annotations

import threading
from collections.abc import Generator
from contextlib import contextmanager


class RunningLoads:
    """How many SQLLoad runs (loads, loaders and sinks) are in progress in this process."""

    def __init__(self) -> None:
        self._lock: threading.Lock = threading.Lock()
        self._count: int = 0

    @contextmanager
    def held(self) -> Generator[None]:
        """Count one run in progress while the block runs."""

        with self._lock:
            self._count += 1
        try:
            yield
        finally:
            with self._lock:
                self._count -= 1

    def any(self) -> bool:
        """Whether a run is in progress."""

        with self._lock:
            return self._count > 0
