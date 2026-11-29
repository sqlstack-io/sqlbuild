"""Cross-domain runtime contract models."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass

from sqlbuild._native import PhaseProgress
from sqlbuild.runtime.contracts.types import ConnectionElapsedCallback


@dataclass(frozen=True)
class ConnectionHooks:
    """Progress and connection lifecycle callbacks for long-running operations."""

    on_progress: Callable[[str | PhaseProgress], None] | None = None
    on_connection_start: Callable[[int], None] | None = None
    on_connection_complete: ConnectionElapsedCallback | None = None
    on_connection_error: ConnectionElapsedCallback | None = None
