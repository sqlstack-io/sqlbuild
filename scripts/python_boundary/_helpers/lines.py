"""Count the Python lines that remain to move to Rust."""

from __future__ import annotations

from pathlib import Path

from scripts.python_boundary.constants import DEFAULT_PACKAGE, SOURCE_ROOTS
from scripts.python_boundary.models import StayEntry


def tracked_python_files(*, root: Path, stays: tuple[StayEntry, ...]) -> tuple[Path, ...]:
    """Every Python file under the source roots outside the modules that stay Python."""
    staying: tuple[Path, ...] = tuple(
        root / SOURCE_ROOTS[entry.package] / entry.path
        for entry in stays
        if entry.package in SOURCE_ROOTS
    )
    tracked: list[Path] = []
    source: str
    for source in SOURCE_ROOTS.values():
        tracked.extend(
            path
            for path in sorted((root / source).rglob("*.py"))
            if not _stays(path=path, staying=staying)
        )
    return tuple(tracked)


def source_location(*, root: Path, path: Path) -> str:
    """`path` relative to its package's source root, prefixed `package:` outside sqlbuild."""
    package: str
    source: str
    for package, source in SOURCE_ROOTS.items():
        if (root / source) in path.parents:
            relative: str = path.relative_to(root / source).as_posix()
            return relative if package == DEFAULT_PACKAGE else f"{package}:{relative}"
    return path.relative_to(root).as_posix()


def _stays(*, path: Path, staying: tuple[Path, ...]) -> bool:
    return any(path == stay or stay in path.parents for stay in staying)


def count_lines(paths: tuple[Path, ...]) -> int:
    """The total physical line count of `paths`."""
    return sum(len(path.read_text(encoding="utf-8").splitlines()) for path in paths)
