"""Judging one compile of a delta series."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class JudgedTestCase:
    description: str
    stderr: str
    expected_fallback_reason: str | None
    reverted: bool
    after_failure: bool
    expected_judgement: tuple[bool, str | None]
