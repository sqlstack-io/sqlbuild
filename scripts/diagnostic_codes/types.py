"""Diagnostic code check enums."""

from __future__ import annotations

from enum import StrEnum


class SharedCodeKind(StrEnum):
    """Whether a code's constants keep one meaning (a mirror) or several (a clash)."""

    MIRROR = "mirror"
    CLASH = "clash"
