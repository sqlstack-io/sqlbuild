"""Diagnostic code check command entrypoint."""

from __future__ import annotations

from pathlib import Path

from scripts.diagnostic_codes._helpers.sources import repository_codes
from scripts.diagnostic_codes._helpers.uniqueness import code_errors
from scripts.diagnostic_codes.constants import SHARED_CODES
from scripts.diagnostic_codes.models import CodeDefinition
from scripts.root_check.main.run_root_check import run_root_check


def run_diagnostic_code_check(argv: list[str] | None = None) -> int:
    """Fail when a diagnostic code gains a second meaning in the code or the docs."""
    return run_root_check(
        argv=argv,
        description=__doc__,
        errors_under=_errors,
        messages=(
            "Diagnostic codes with more than one meaning:",
            "Each diagnostic code has one docs row and one constant name, or a recorded entry.",
        ),
    )


def _errors(root: Path) -> tuple[str, ...]:
    codes: tuple[tuple[CodeDefinition, ...], tuple[CodeDefinition, ...]] = repository_codes(
        root=root
    )
    return code_errors(definitions=codes[0], rows=codes[1], shared=SHARED_CODES)
