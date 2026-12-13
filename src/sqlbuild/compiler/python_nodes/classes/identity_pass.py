"""Source facts that every Python-node identity built in one discovery pass shares."""

from __future__ import annotations

import ast
import inspect
import os
from collections.abc import Callable
from importlib.util import decode_source
from pathlib import Path
from types import ModuleType
from typing import cast

from sqlbuild.compiler.python_nodes._helpers.module_imports import imported_files
from sqlbuild.compiler.python_nodes._helpers.object_source import (
    called_references,
    class_starts,
    hash_text,
    normalized_code,
    normalized_source,
    parse_source,
    source_file,
)


class IdentityPass:
    """Read, parse, hash and resolve each object, text or path once; facts keep objects alive."""

    def __init__(self) -> None:
        self._facts: dict[tuple[str, int], tuple[object, object]] = {}
        self._class_starts: dict[str, tuple[list[str], dict[str, int]]] = {}
        self._resolved: dict[str, Path] = {}
        self._parts: dict[str, tuple[str, ...]] = {}
        self._trees: dict[str, ast.Module | None] = {}
        self._normalized: dict[str, str] = {}
        self._hashes: dict[str, str] = {}
        self._files: dict[str, str] = {}
        self._imports: dict[str, tuple[Path, ...]] = {}

    def source_path(self, obj: object) -> Path | None:
        """The file `inspect` reads `obj`'s source from."""

        return self._fact(name="source_path", obj=obj, compute=source_file)

    def source(self, obj: object) -> str:
        """`obj`'s dedented, stripped source."""

        return self._fact(
            name="source",
            obj=obj,
            compute=lambda item: normalized_source(obj=item, class_starts=self._starts),
        )

    def source_hash(self, obj: object) -> str:
        """The SHA-256 of `obj`'s source without comments, docstrings or formatting."""

        return self.code_hash(self.source(obj))

    def module_source(self, path: Path) -> str:
        """The file at `path` without comments, docstrings or formatting."""

        return self.normalized(self._read(path))

    def module_hash(self, path: Path) -> str:
        """The SHA-256 of `module_source(path)`."""

        return self.code_hash(self._read(path))

    def imported_files(self, *, path: Path, search_roots: tuple[Path, ...]) -> tuple[Path, ...]:
        """The files `path`'s imports and package initializers run; roots are fixed per pass."""

        imports: tuple[Path, ...] | None = self._imports.get(str(path))
        if imports is None:
            imports = imported_files(
                path=path, tree=self._tree(self._read(path)), search_roots=search_roots
            )
            self._imports[str(path)] = imports
        return imports

    def normalized(self, text: str) -> str:
        """`text` without comments, docstrings or formatting; unparsable text is kept as is."""

        normalized: str | None = self._normalized.get(text)
        if normalized is None:
            tree: ast.Module | None = self._tree(text)
            normalized = text if tree is None else normalized_code(tree)
            self._normalized[text] = normalized
        return normalized

    def code_hash(self, text: str) -> str:
        """The SHA-256 of `normalized(text)`."""

        digest: str | None = self._hashes.get(text)
        if digest is None:
            digest = hash_text(self.normalized(text))
            self._hashes[text] = digest
        return digest

    def references(self, obj: object) -> tuple[tuple[str, ...], ...]:
        """The dotted names `obj`'s source calls."""

        return self._fact(name="references", obj=obj, compute=self._references)

    def module(self, obj: object) -> ModuleType | None:
        """The module `obj` belongs to."""

        return self._fact(name="module", obj=obj, compute=inspect.getmodule)

    def resolved(self, path: Path) -> Path:
        """`path.resolve()`."""

        key: str = str(path)
        resolved: Path | None = self._resolved.get(key)
        if resolved is None:
            resolved = path.resolve()
            self._resolved[key] = resolved
        return resolved

    def parts(self, path: Path) -> tuple[str, ...]:
        """`path.parts` as `PurePath` equality compares them, case-folded where paths are."""

        key: str = str(path)
        parts: tuple[str, ...] | None = self._parts.get(key)
        if parts is None:
            parts = tuple(os.path.normcase(part) for part in path.parts)
            self._parts[key] = parts
        return parts

    def _starts(self, *, file: str, lines: list[str]) -> dict[str, int]:
        cached: tuple[list[str], dict[str, int]] | None = self._class_starts.get(file)
        if cached is None or cached[0] is not lines:
            tree: ast.Module | None = self._tree("".join(lines))
            cached = (lines, {} if tree is None else class_starts(tree))
            self._class_starts[file] = cached
        return cached[1]

    def _references(self, obj: object) -> tuple[tuple[str, ...], ...]:
        tree: ast.Module | None = self._tree(self.source(obj))
        return () if tree is None else called_references(tree)

    def _tree(self, text: str) -> ast.Module | None:
        """`text` parsed once; normalizing later drops the tree's docstrings, never its calls."""

        if text not in self._trees:
            self._trees[text] = parse_source(text)
        return self._trees[text]

    def _read(self, path: Path) -> str:
        text: str | None = self._files.get(str(path))
        if text is None:
            try:
                text = decode_source(path.read_bytes())
            except (OSError, SyntaxError, UnicodeDecodeError):
                text = ""
            self._files[str(path)] = text
        return text

    def _fact[Fact](self, *, name: str, obj: object, compute: Callable[[object], Fact]) -> Fact:
        entry: tuple[object, object] | None = self._facts.get((name, id(obj)))
        if entry is None:
            entry = (obj, compute(obj))
            self._facts[(name, id(obj))] = entry
        return cast(Fact, entry[1])
