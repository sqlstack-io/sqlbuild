"""Apply the control writer boundary to the server Cargo resolved for SQLBuild."""

from __future__ import annotations

from pathlib import Path

from scripts.fensu_policy._helpers.unused_state import writer_access_lines
from scripts.root_check.main.run_root_check import run_root_check


def check_server_liveness(argv: list[str] | None = None) -> int:
    """Lease renewal and health probes must stay responsive when the writer is busy."""
    return run_root_check(
        argv=argv,
        description=__doc__,
        errors_under=_writer_access,
        messages=(
            "Server liveness depends on the writer:",
            "Server liveness paths are independent.",
        ),
    )


def _writer_access(root: Path) -> tuple[str, ...]:
    errors: list[str] = []
    for path in ("scheduler/_helpers/leadership.rs", "health/main/probe_control_database.rs"):
        source: str = (root / "src" / path).read_text(encoding="utf-8")
        for line in writer_access_lines(source=source):
            errors.append(f"dagnet-server/src/{path}:{line}: XSB084: control writer access")
    return tuple(errors)
