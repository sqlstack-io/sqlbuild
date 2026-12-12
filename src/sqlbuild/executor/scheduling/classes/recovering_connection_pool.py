"""A worker connection pool that checks connections in doubt before reuse."""

from __future__ import annotations

import queue
from typing import Any

from sqlbuild.runtime.execution_limits.classes.connection_recovery import ConnectionRecovery


class RecoveringConnectionPool(queue.Queue[Any]):
    """Returns each connection to the pool healthy and hands out none a long idle wait dropped."""

    def __init__(self, *, recovery: ConnectionRecovery) -> None:
        super().__init__()
        self._recovery: ConnectionRecovery = recovery

    def put(self, item: Any, block: bool = True, timeout: float | None = None) -> None:
        returned: Any = item
        try:
            returned = self._recovery.usable(item)
        finally:
            self._recovery.released(returned)
            super().put(returned, block=block, timeout=timeout)

    def get(self, block: bool = True, timeout: float | None = None) -> Any:
        return self._recovery.reused(super().get(block=block, timeout=timeout))
