"""Errors that end a build."""

from __future__ import annotations


class BuildSchedulerError(RuntimeError):
    """The build scheduler's own work failed, so the build stopped."""
