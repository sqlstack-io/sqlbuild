"""Seed executor types."""

from __future__ import annotations

from typing import Any, Protocol

from sqlbuild.executor.auditing.models import AuditExecutionResult

type SeedFailure = dict[str, Any]


class SeedAudits(Protocol):
    """Runs a seed's audits, reading each relation `overrides` names in its place."""

    def __call__(self, *, overrides: dict[str, str] | None) -> tuple[AuditExecutionResult, ...]: ...
