"""Direct wrapper for the Fensu scope check."""

from __future__ import annotations

from scripts.fensu_scopes.main.check import run_fensu_scope_check


def main(argv: list[str] | None = None) -> int:
    """Check that every Fensu path scope, prefix and allow or owner entry matches a file."""
    return run_fensu_scope_check(argv)


if __name__ == "__main__":
    raise SystemExit(main())
