"""Diagnostic code check models."""

from __future__ import annotations

from dataclasses import dataclass

from scripts.diagnostic_codes.types import SharedCodeKind


@dataclass(frozen=True)
class CodeDefinition:
    """One constant that holds a diagnostic code, and where it is."""

    code: str
    name: str
    location: str


@dataclass(frozen=True)
class SharedCode:
    """A code main already defines under more than one constant name."""

    kind: SharedCodeKind
    names: frozenset[str]
