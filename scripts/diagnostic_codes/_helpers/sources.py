"""The code definitions and docs rows a repository checkout holds."""

from __future__ import annotations

from pathlib import Path

from scripts.diagnostic_codes._helpers.definitions import (
    docs_rows,
    python_definitions,
    rust_definitions,
)
from scripts.diagnostic_codes.constants import (
    DOCS_ROOT,
    DOCS_SUFFIXES,
    PYTHON_ROOTS,
    RUST_ROOT,
    RUST_TEST_DIRECTORY,
    RUST_TEST_MODULE,
)
from scripts.diagnostic_codes.models import CodeDefinition


def repository_codes(
    *, root: Path
) -> tuple[tuple[CodeDefinition, ...], tuple[CodeDefinition, ...]]:
    """Python and non-test Rust code constants, then docs code table rows, under `root`."""
    definitions: list[CodeDefinition] = []
    for python_root in PYTHON_ROOTS:
        for path in sorted((root / python_root).rglob("*.py")):
            definitions.extend(
                python_definitions(location=_relative(root=root, path=path), text=_text(path))
            )
    for path in sorted((root / RUST_ROOT).rglob("*.rs")):
        if RUST_TEST_DIRECTORY not in path.parts and path.name != RUST_TEST_MODULE:
            definitions.extend(
                rust_definitions(location=_relative(root=root, path=path), text=_text(path))
            )
    rows: list[CodeDefinition] = []
    for path in sorted((root / DOCS_ROOT).rglob("*")):
        if path.suffix in DOCS_SUFFIXES:
            rows.extend(docs_rows(location=_relative(root=root, path=path), text=_text(path)))
    return tuple(definitions), tuple(rows)


def _relative(*, root: Path, path: Path) -> str:
    return path.relative_to(root).as_posix()


def _text(path: Path) -> str:
    return path.read_text(encoding="utf-8")
