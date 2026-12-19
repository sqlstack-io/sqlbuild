"""Dagnet engine constants."""

from __future__ import annotations

CANCEL_GRACE_SECONDS: float = 5.0
WORKER_THREAD_PREFIX: str = "sqlbuild-build"
ABANDONABLE_THREAD_PREFIX: str = "sqlbuild-item"
