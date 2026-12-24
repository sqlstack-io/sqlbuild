"""Find Fensu path scopes, prefixes and allow or owner entries that match no file."""

from __future__ import annotations

import ast
import tomllib
from collections.abc import Iterator
from pathlib import Path

from scripts.fensu_scopes.constants import (
    ENTRY_NOTE_SEPARATOR,
    FENSU_CONFIG,
    GLOB_CHARACTERS,
    PATH_ROOTS,
    POLICY_CONSTANTS,
    PROSE_KEYS,
    SYMBOL_SEPARATOR,
)


def config_entries(*, config: object, where: str) -> Iterator[tuple[str, str]]:
    """Each path entry in a parsed TOML value, as (where, entry), skipping prose fields."""
    if isinstance(config, dict):
        key: str
        value: object
        for key, value in config.items():
            if key not in PROSE_KEYS:
                yield from config_entries(config=value, where=f"{where}.{key}")
    elif isinstance(config, list):
        index: int
        item: object
        for index, item in enumerate(config):
            yield from config_entries(config=item, where=f"{where}[{index}]")
    elif isinstance(config, str) and config.startswith(PATH_ROOTS):
        yield where, config


def constant_entries(*, source: str) -> Iterator[tuple[str, str]]:
    """Each path string in module-level constants, as (constant name, entry)."""
    node: ast.stmt
    for node in ast.parse(source).body:
        target: ast.expr | None = (
            node.targets[0]
            if isinstance(node, ast.Assign)
            else node.target
            if isinstance(node, ast.AnnAssign)
            else None
        )
        if not isinstance(target, ast.Name) or node.value is None:
            continue
        value: ast.AST
        for value in ast.walk(node.value):
            if (
                isinstance(value, ast.Constant)
                and isinstance(value.value, str)
                and value.value.startswith(PATH_ROOTS)
            ):
                yield target.id, value.value


def matches_a_file(*, root: Path, entry: str) -> bool:
    """Whether `entry`, a path, directory, name prefix or glob, matches anything under `root`."""
    path: str = entry.split(ENTRY_NOTE_SEPARATOR, 1)[0].strip()
    head: str
    rest: str
    head, _, rest = path.partition(SYMBOL_SEPARATOR)
    if rest:
        path = head
    if any(character in path for character in GLOB_CHARACTERS):
        return next(root.glob(path.rstrip("/")), None) is not None
    if (root / path).exists():
        return True
    parent: Path = (root / path).parent
    name: str = Path(path).name
    return parent.is_dir() and any(child.name.startswith(name) for child in parent.iterdir())


def get_fensu_scope_errors(root: Path) -> tuple[str, ...]:
    """Each Fensu path entry under `root` that matches no file, with where it is set."""
    entries: list[tuple[str, str]] = [
        *config_entries(
            config=tomllib.loads((root / FENSU_CONFIG).read_text()), where=FENSU_CONFIG
        ),
        *(
            (f"{POLICY_CONSTANTS} {name}", entry)
            for name, entry in constant_entries(source=(root / POLICY_CONSTANTS).read_text())
        ),
    ]
    return tuple(
        f"{where}: {entry}"
        for where, entry in entries
        if not matches_a_file(root=root, entry=entry)
    )
