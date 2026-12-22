"""Check the pinned server's liveness paths."""

from __future__ import annotations

from scripts.fensu_policy.main.check_server_liveness import check_server_liveness


def main(argv: list[str] | None = None) -> int:
    """Keep scheduler renewal and health probes independent of the control writer."""
    return check_server_liveness(argv)


if __name__ == "__main__":
    raise SystemExit(main())
