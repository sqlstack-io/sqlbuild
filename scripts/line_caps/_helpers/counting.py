"""Run fensu with chosen crate caps, and count capped crates' code lines as fensu counts them."""

from __future__ import annotations

import contextlib
import fcntl
import hashlib
import subprocess
import sys
import tempfile
from collections.abc import Iterator
from pathlib import Path

from scripts.line_caps._helpers.config import with_caps
from scripts.line_caps.constants import COUNT_FAULT, FAULT_LOCATION, FENSU_FILE
from scripts.line_caps.exceptions import LineCapsError

_FENSU_BESIDE_INTERPRETER: Path = Path(sys.executable).with_name("fensu")
_FENSU: tuple[str, ...] = (
    str(_FENSU_BESIDE_INTERPRETER) if _FENSU_BESIDE_INTERPRETER.exists() else "fensu",
    "check",
)


def run_fensu(*, root: Path, caps: dict[str, int], arguments: tuple[str, ...]) -> int:
    """Run `fensu check` over `root` with the given crate caps, printing its output."""
    with _caps_applied(root=root, caps=caps):
        return subprocess.run((*_FENSU, *arguments), cwd=root, check=False).returncode


def crate_counts(*, root: Path, caps: tuple[str, ...]) -> dict[str, int]:
    """The code lines of each capped crate in `root`, read from fensu's fault under a zero cap."""
    with _caps_applied(root=root, caps=dict.fromkeys(caps, 0)):
        output: str = subprocess.run(
            (*_FENSU, "--no-color", "--no-cache", "--target", "rust"),
            cwd=root,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            check=False,
        ).stdout
    counts: dict[str, int] = {}
    pending: int | None = None
    for line in output.splitlines():
        if fault := COUNT_FAULT.search(line):
            pending = int(fault.group(1).replace(",", ""))
        elif pending is not None and (location := FAULT_LOCATION.match(line)):
            if location.group(1) in caps:
                counts[location.group(1)] = pending
            pending = None
    missing: tuple[str, ...] = tuple(cap for cap in caps if cap not in counts)
    if missing:
        raise LineCapsError(f"fensu reported no code-line count for {', '.join(missing)}")
    return counts


@contextlib.contextmanager
def base_checkout(*, root: Path, base: str) -> Iterator[Path]:
    """A detached worktree of `base`, removed afterwards."""
    with tempfile.TemporaryDirectory(prefix="line-cap-base-") as parent:
        path: Path = Path(parent) / "base"
        subprocess.run(
            ("git", "worktree", "add", "--quiet", "--detach", str(path), base),
            cwd=root,
            check=True,
        )
        try:
            yield path
        finally:
            subprocess.run(
                ("git", "worktree", "remove", "--force", str(path)), cwd=root, check=False
            )


@contextlib.contextmanager
def _caps_applied(*, root: Path, caps: dict[str, int]) -> Iterator[None]:
    """fensu.toml rewritten with `caps` while fensu runs, then restored byte for byte."""
    config: Path = root / FENSU_FILE
    digest: str = hashlib.sha256(str(root.resolve()).encode()).hexdigest()[:16]
    lock: Path = Path(tempfile.gettempdir()) / f"line-caps-{digest}.lock"
    with lock.open("w") as handle:
        fcntl.flock(handle, fcntl.LOCK_EX)
        original: bytes = config.read_bytes()
        try:
            config.write_text(with_caps(fensu_text=original.decode(), caps=caps))
            yield
        finally:
            config.write_bytes(original)
