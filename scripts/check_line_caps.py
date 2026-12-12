"""Direct wrapper for the crate code-line cap check."""

from __future__ import annotations

from scripts.line_caps.main.check import run_line_caps_check


def main(argv: list[str] | None = None) -> int:
    """Run fensu with each crate cap raised by its allowances, and check allowances are exact."""
    return run_line_caps_check(argv)


if __name__ == "__main__":
    raise SystemExit(main())
