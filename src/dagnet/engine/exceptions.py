"""Dagnet engine errors."""

from __future__ import annotations


class EngineStateError(RuntimeError):
    """Raised when the engine reaches a state its inputs should have made impossible."""
