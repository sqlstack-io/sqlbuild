"""SQLBabel pin check command entrypoint."""

from __future__ import annotations

from scripts.root_check.main.run_root_check import run_root_check
from scripts.sqlbabel_pin._helpers.pins import get_sqlbabel_pin_errors


def run_sqlbabel_pin_check(argv: list[str] | None = None) -> int:
    """Fail unless the Rust crates build from the tag of the Python package's SQLBabel release."""
    return run_root_check(
        argv=argv,
        description=__doc__,
        errors_under=get_sqlbabel_pin_errors,
        messages=(
            "Pin SQLBabel's Rust crates to the release tag of the Python package's version:",
            "SQLBabel's Rust crates and Python package come from the same release.",
        ),
    )
