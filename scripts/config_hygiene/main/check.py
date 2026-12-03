"""Configuration hygiene check command entrypoint."""

from __future__ import annotations

from scripts.config_hygiene._helpers.identifiers import get_config_hygiene_errors
from scripts.root_check.main.run_root_check import run_root_check


def run_config_hygiene_check(argv: list[str] | None = None) -> int:
    """Fail when configuration that CI prints cites a private issue-tracker identifier."""
    return run_root_check(
        argv=argv,
        description=__doc__,
        errors_under=get_config_hygiene_errors,
        messages=(
            "Reword these lines without issue-tracker identifiers:",
            "Checked configuration cites no issue-tracker identifiers.",
        ),
    )
