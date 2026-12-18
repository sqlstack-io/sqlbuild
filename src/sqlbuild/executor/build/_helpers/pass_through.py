"""The nodes a build leaves out that still sit between two of its nodes."""

from __future__ import annotations

from collections.abc import Iterable, Mapping, Set

from sqlbuild._native import CompiledObjectKey


def pass_through_nodes(
    *,
    keys: Iterable[CompiledObjectKey],
    selected: Set[CompiledObjectKey],
    ended: Set[CompiledObjectKey],
    upstream: Mapping[CompiledObjectKey, tuple[CompiledObjectKey, ...]],
) -> frozenset[CompiledObjectKey]:
    """Unselected nodes on a path from a selected node still to run to one of `keys`.

    A build node waits on these as on its direct upstreams, and each ends once what it waits on
    has, so a node never reads, through a view the build skips, data an ancestor in the same
    build is still replacing. Each unselected node is visited once.
    """

    waiting: dict[CompiledObjectKey, bool] = {}
    for key in keys:
        for dep in upstream.get(key, ()):
            if dep not in selected:
                _walk(node=dep, selected=selected, ended=ended, upstream=upstream, waiting=waiting)
    return frozenset(node for node, waits in waiting.items() if waits)


def _walk(
    *,
    node: CompiledObjectKey,
    selected: Set[CompiledObjectKey],
    ended: Set[CompiledObjectKey],
    upstream: Mapping[CompiledObjectKey, tuple[CompiledObjectKey, ...]],
    waiting: dict[CompiledObjectKey, bool],
) -> None:
    """Record in `waiting` whether the unselected `node`, and those under it, wait on a node."""

    stack: list[CompiledObjectKey] = [node]
    while stack:
        current: CompiledObjectKey = stack[-1]
        if current in waiting:
            _ = stack.pop()
            continue
        deps: tuple[CompiledObjectKey, ...] = upstream.get(current, ())
        pending: list[CompiledObjectKey] = [
            dep for dep in deps if dep not in selected and dep not in waiting
        ]
        if pending:
            stack.extend(pending)
            continue
        waiting[current] = any(
            dep not in ended if dep in selected else waiting[dep] for dep in deps
        )
        _ = stack.pop()
