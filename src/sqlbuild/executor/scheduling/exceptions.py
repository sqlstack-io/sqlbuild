"""Errors raised when a failed node result is built the wrong way."""

from __future__ import annotations


class FailedResultError(TypeError):
    """Raised when `failed_result` is given a result it can't build or fields it fills itself."""
