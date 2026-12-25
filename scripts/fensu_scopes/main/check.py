"""Fensu scope check command entrypoint."""

from __future__ import annotations

from scripts.fensu_scopes._helpers.scan import get_fensu_scope_errors
from scripts.root_check.main.run_root_check import run_root_check


def run_fensu_scope_check(argv: list[str] | None = None) -> int:
    """Fail when a Fensu path scope, prefix or allow or owner entry matches no file."""
    return run_root_check(
        argv=argv,
        description=__doc__,
        errors_under=get_fensu_scope_errors,
        messages=(
            "Remove or repoint these Fensu entries; each matches no file:",
            "Every Fensu path scope, prefix and allow or owner entry matches a file.",
        ),
    )
