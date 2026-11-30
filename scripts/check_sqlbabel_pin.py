"""Direct wrapper for the SQLBabel pin check."""

from __future__ import annotations

from scripts.sqlbabel_pin.main.check import run_sqlbabel_pin_check


def main(argv: list[str] | None = None) -> int:
    """Check that SQLBabel's Rust crates and Python package come from one release."""
    return run_sqlbabel_pin_check(argv)


if __name__ == "__main__":
    raise SystemExit(main())
