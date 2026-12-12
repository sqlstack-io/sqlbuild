"""Direct wrapper for Verify's focused DuckDB E2E matrix."""

from __future__ import annotations

from scripts.verify_focus.main.select import run_verify_focus


def main(argv: list[str] | None = None) -> int:
    """Print the DuckDB E2E shards a full run or a pull request's change selects."""
    return run_verify_focus(argv)


if __name__ == "__main__":
    raise SystemExit(main())
