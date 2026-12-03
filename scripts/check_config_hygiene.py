"""Direct wrapper for the configuration hygiene check."""

from __future__ import annotations

from scripts.config_hygiene.main.check import run_config_hygiene_check


def main(argv: list[str] | None = None) -> int:
    """Check that configuration CI prints cites no issue-tracker identifiers."""
    return run_config_hygiene_check(argv)


if __name__ == "__main__":
    raise SystemExit(main())
