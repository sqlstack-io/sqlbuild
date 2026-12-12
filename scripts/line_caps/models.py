"""Data models of crate code-line caps and their growth allowances."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class Allowance:
    """Code lines one change adds to a capped crate, and why."""

    file: str
    cap: str
    lines: int
    reason: str


@dataclass(frozen=True)
class CapChange:
    """One change's caps, allowances and measured crate code lines, before and after it."""

    base_caps: dict[str, int]
    head_caps: dict[str, int]
    added: tuple[Allowance, ...]
    folded: tuple[Allowance, ...]
    base_counts: dict[str, int]
    head_counts: dict[str, int]
    exact: bool = True
