"""The source files one Python module executes through its imports and package initializers."""

from __future__ import annotations

import ast
from pathlib import Path

_INIT_FILE: str = "__init__.py"
_STAR_IMPORT: str = "*"


def imported_files(
    *, path: Path, tree: ast.Module | None, search_roots: tuple[Path, ...]
) -> tuple[Path, ...]:
    """Files `path`'s imports run, resolved as the import system would, plus package inits."""

    files: list[Path] = _package_inits(path)
    if tree is None:
        return tuple(files)
    node: ast.AST
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                files.extend(_absolute(parts=alias.name.split("."), search_roots=search_roots))
        elif isinstance(node, ast.ImportFrom):
            files.extend(_from_import(node=node, path=path, search_roots=search_roots))
    return tuple(dict.fromkeys(files))


def _from_import(*, node: ast.ImportFrom, path: Path, search_roots: tuple[Path, ...]) -> list[Path]:
    module: list[str] = node.module.split(".") if node.module else []
    targets: list[list[str]] = [module]
    for alias in node.names:
        if alias.name != _STAR_IMPORT:
            targets.append([*module, alias.name])
    found: list[Path] = []
    if node.level == 0:
        for parts in targets:
            found.extend(_absolute(parts=parts, search_roots=search_roots))
        return found
    base: Path = path.parent
    for _ in range(node.level - 1):
        base = base.parent
    for parts in targets:
        found.extend(_prefix_files(base=base, parts=parts))
    return found


def _absolute(*, parts: list[str], search_roots: tuple[Path, ...]) -> list[Path]:
    """The files importing `parts` runs, from the first root with its package, else its folder."""

    root: Path
    for root in search_roots:
        if _module_file(base=root, parts=parts[:1]) is not None:
            return _prefix_files(base=root, parts=parts)
    for root in search_roots:
        if (root / parts[0]).is_dir():
            return _prefix_files(base=root, parts=parts)
    return []


def _prefix_files(*, base: Path, parts: list[str]) -> list[Path]:
    """Each of `base/parts[:1]`, `base/parts[:2]`, … that is a module or package initializer."""

    files: list[Path] = []
    end: int
    for end in range(1, len(parts) + 1):
        file: Path | None = _module_file(base=base, parts=parts[:end])
        if file is not None:
            files.append(file)
    return files


def _module_file(*, base: Path, parts: list[str]) -> Path | None:
    candidate: Path = base.joinpath(*parts)
    package: Path = candidate / _INIT_FILE
    if package.is_file():
        return package
    module: Path = candidate.with_name(f"{candidate.name}.py")
    if parts and module.is_file():
        return module
    return None


def _package_inits(path: Path) -> list[Path]:
    """The `__init__.py` of each package enclosing `path`, innermost first."""

    inits: list[Path] = []
    for parent in path.parents:
        init: Path = parent / _INIT_FILE
        if not init.is_file():
            break
        if init != path:
            inits.append(init)
    return inits
