"""Normalize the targets a Python node is declared for."""

from __future__ import annotations

from collections.abc import Sequence

from sqlbuild._native import PythonNodeDiscoveryError


def normalize_targets(targets: Sequence[str]) -> tuple[str, ...]:
    """The target names `targets` lists, in order; a bare string or a non-name is refused."""

    if isinstance(targets, str):
        raise PythonNodeDiscoveryError(
            f'targets takes a list of target names, such as targets=["{targets}"]'
        )
    names: tuple[str, ...] = tuple(targets)
    for name in names:
        if not isinstance(name, str) or not name:
            raise PythonNodeDiscoveryError(f"targets lists {name!r}, which is not a target name")
    return names
