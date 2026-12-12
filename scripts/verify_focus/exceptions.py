"""Focused DuckDB E2E selection failures."""


class VerifyFocusError(RuntimeError):
    """Raised when the Makefile does not define a shard's test paths."""
