"""The left-out nodes a build waits through, and the readers each still passes reads on to."""

from __future__ import annotations

from collections.abc import Iterable, Set

from sqlbuild._native import CompiledObjectKey
from sqlbuild.executor.build._helpers.scheduler import pass_through_nodes
from sqlbuild.executor.build.classes.end_audits import EndAudits
from sqlbuild.executor.build.types import NodeDeps


class PassThrough:
    """Left-out nodes between a selected node still to run and a selected reader or gating audit."""

    def __init__(
        self,
        *,
        selected: Set[CompiledObjectKey] = frozenset(),
        ended: Set[CompiledObjectKey] = frozenset(),
        deps: tuple[NodeDeps, NodeDeps] | None = None,
        end_audits: EndAudits | None = None,
    ) -> None:
        upstream, downstream = deps or ({}, {})
        audits: EndAudits = end_audits or EndAudits()
        self.nodes: frozenset[CompiledObjectKey] = pass_through_nodes(
            selected=selected, ended=ended, upstream=upstream, also_read=audits.reads()
        )
        self._selected: Set[CompiledObjectKey] = selected
        self._done: Set[CompiledObjectKey] = ended
        self._upstream: NodeDeps = upstream
        self._end_audits: EndAudits = audits
        self._reading: dict[CompiledObjectKey, int] = {
            node: sum(
                reader in self.nodes or reader in selected
                for reader in audits.after(key=node, deps=downstream)
            )
            for node in self.nodes
        }
        self._ended: set[CompiledObjectKey] = set()

    def waits(self) -> dict[CompiledObjectKey, int]:
        """How many nodes each selected node still to run, and each pass-through node, waits for."""

        return {
            key: sum(
                dep in self.nodes or (dep in self._selected and dep not in self._done)
                for dep in self._before(key)
            )
            for key in (*self._selected, *self.nodes)
            if key in self.nodes or key not in self._done
        }

    def ended(self, keys: Iterable[CompiledObjectKey]) -> set[CompiledObjectKey]:
        """Note that `keys` ended; what the pass-through nodes they drained read, now releasable."""

        freed: set[CompiledObjectKey] = set()
        stack: list[CompiledObjectKey] = [
            key for key in keys if key in self._selected or key in self.nodes
        ]
        while stack:
            key: CompiledObjectKey = stack.pop()
            if key in self._ended:
                continue
            self._ended.add(key)
            for read in self._before(key):
                if read in self._reading:
                    self._reading[read] -= 1
                    if self._reading[read] == 0:
                        stack.append(read)
                        freed.update(self._before(read))
        return freed

    def open(self, node: CompiledObjectKey) -> bool:
        """Whether the pass-through `node` still has a reader in the build to pass reads on to."""

        return node in self.nodes and node not in self._ended

    def _before(self, key: CompiledObjectKey) -> tuple[CompiledObjectKey, ...]:
        return self._end_audits.before(key=key, deps=self._upstream)
