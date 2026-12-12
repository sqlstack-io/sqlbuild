"""Direct wrapper for the diagnostic code uniqueness check."""

from __future__ import annotations

from scripts.diagnostic_codes.main.check import run_diagnostic_code_check


def main(argv: list[str] | None = None) -> int:
    """Check each diagnostic code has one meaning."""
    return run_diagnostic_code_check(argv)


if __name__ == "__main__":
    raise SystemExit(main())
