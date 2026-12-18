"""The selected nodes a build node reads only through nodes the build leaves out."""

from __future__ import annotations

from collections.abc import Iterable, Mapping, Set

from sqlbuild._native import CompiledObjectKey


def hidden_upstreams(
    *,
    keys: Iterable[CompiledObjectKey],
    selected: Set[CompiledObjectKey],
    upstream: Mapping[CompiledObjectKey, tuple[CompiledObjectKey, ...]],
) -> dict[CompiledObjectKey, frozenset[CompiledObjectKey]]:
    """Each key's selected ancestors that only unselected nodes connect it to, when it has any.

    A node waits for these as it waits for its direct upstreams, so it never reads, through a
    view or other node this build skips, data an ancestor in the same build is still replacing.
    Each unselected node is walked once, so a build costs one pass over the ancestors it skips.
    """

    reached: dict[CompiledObjectKey, frozenset[CompiledObjectKey]] = {}
    hidden: dict[CompiledObjectKey, frozenset[CompiledObjectKey]] = {}
    for key in keys:
        direct: tuple[CompiledObjectKey, ...] = upstream.get(key, ())
        through: frozenset[CompiledObjectKey] = (
            frozenset()
            .union(
                *(
                    _selected_through(
                        node=dep, selected=selected, upstream=upstream, reached=reached
                    )
                    for dep in direct
                    if dep not in selected
                )
            )
            .difference(direct)
        )
        if through:
            hidden[key] = through
    return hidden


def _selected_through(
    *,
    node: CompiledObjectKey,
    selected: Set[CompiledObjectKey],
    upstream: Mapping[CompiledObjectKey, tuple[CompiledObjectKey, ...]],
    reached: dict[CompiledObjectKey, frozenset[CompiledObjectKey]],
) -> frozenset[CompiledObjectKey]:
    """The nearest selected ancestors of the unselected `node`, remembered in `reached`."""

    stack: list[CompiledObjectKey] = [node]
    while stack:
        current: CompiledObjectKey = stack[-1]
        if current in reached:
            _ = stack.pop()
            continue
        deps: tuple[CompiledObjectKey, ...] = upstream.get(current, ())
        pending: list[CompiledObjectKey] = [
            dep for dep in deps if dep not in selected and dep not in reached
        ]
        if pending:
            stack.extend(pending)
            continue
        reached[current] = frozenset(dep for dep in deps if dep in selected).union(
            *(reached[dep] for dep in deps if dep not in selected)
        )
        _ = stack.pop()
    return reached[node]
