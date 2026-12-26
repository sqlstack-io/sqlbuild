"""Read the functions of SQLBuild's sources and of the DagNet checkout it pins."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any

from scripts.dagnet_copies._helpers.functions import functions_in
from scripts.dagnet_copies.constants import (
    CRATE_MANIFEST_DEPTH,
    DAGNET_PREFIX,
    DAGNET_SOURCE,
    DAGNET_UI,
    RUST_SUFFIXES,
    SKIPPED_DIRECTORIES,
    SKIPPED_SUFFIXES,
    SQLBUILD_CRATES,
    SQLBUILD_UI,
    UI_SUFFIXES,
)
from scripts.dagnet_copies.exceptions import DagnetCopiesError
from scripts.dagnet_copies.models import Function


def pinned_dagnet(root: Path) -> Path:
    """The checkout of the DagNet commit SQLBuild's Cargo lock pins, as cargo fetched it."""
    metadata: dict[str, Any] = json.loads(
        subprocess.run(
            [
                "cargo",
                "metadata",
                "--format-version",
                "1",
                "--manifest-path",
                str(root / "Cargo.toml"),
            ],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
    )
    for package in metadata["packages"]:
        if (package.get("source") or "").startswith(DAGNET_SOURCE):
            return Path(package["manifest_path"]).parents[CRATE_MANIFEST_DEPTH]
    raise DagnetCopiesError(
        "SQLBuild's Cargo lock pins no DagNet crate from git; pass --dagnet with a checkout"
    )


def _sources(*, base: Path, suffixes: tuple[str, ...]) -> list[Path]:
    """Source files under `base`, tests, mocks, fixtures and dependencies left out."""
    return sorted(
        path
        for path in base.rglob("*")
        if path.suffix in suffixes
        and not path.name.endswith(SKIPPED_SUFFIXES)
        and not SKIPPED_DIRECTORIES & set(path.relative_to(base).parts)
    )


def _functions(
    *, base: Path, roots: list[Path], suffixes: tuple[str, ...], prefix: str
) -> list[Function]:
    """The functions of every source under `roots`, named by their path from `base`."""
    found: list[Function] = []
    for source_root in roots:
        if not source_root.is_dir():
            continue
        for path in _sources(base=source_root, suffixes=suffixes):
            name: str = prefix + path.relative_to(base).as_posix()
            found.extend(functions_in(path=name, text=path.read_text(encoding="utf-8")))
    return found


def _crate_sources(crates: Path) -> list[Path]:
    """The `src` directory of each crate under `crates`."""
    return sorted(path / "src" for path in crates.iterdir() if (path / "src").is_dir())


def sqlbuild_functions(root: Path) -> tuple[list[Function], list[Function]]:
    """SQLBuild's UI functions and Rust functions, tests and mocks left out."""
    return (
        _functions(base=root, roots=[root / SQLBUILD_UI], suffixes=UI_SUFFIXES, prefix=""),
        _functions(
            base=root,
            roots=_crate_sources(root / SQLBUILD_CRATES),
            suffixes=RUST_SUFFIXES,
            prefix="",
        ),
    )


def dagnet_functions(checkout: Path) -> tuple[list[Function], list[Function]]:
    """A DagNet checkout's shared UI functions and Rust functions, tests left out."""
    return (
        _functions(
            base=checkout,
            roots=[checkout / part for part in DAGNET_UI],
            suffixes=UI_SUFFIXES,
            prefix=DAGNET_PREFIX,
        ),
        _functions(
            base=checkout,
            roots=_crate_sources(checkout / "crates"),
            suffixes=RUST_SUFFIXES,
            prefix=DAGNET_PREFIX,
        ),
    )
