"""Generic serial scheduler for lifecycle-aware mixed execution graphs."""

from __future__ import annotations

from collections.abc import Callable

from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.scheduling.classes.lifecycle_concurrency import LifecycleConcurrency
from sqlbuild.executor.scheduling.classes.lifecycle_progress import LifecycleProgress
from sqlbuild.executor.scheduling.models import (
    LifecycleExecutionNode,
    LifecycleNodeResult,
    LifecycleSchedulerResult,
)


def run_lifecycle_scheduler(
    *,
    nodes: tuple[LifecycleExecutionNode, ...],
    handler: Callable[[LifecycleExecutionNode], LifecycleNodeResult],
    skip: Callable[[LifecycleExecutionNode], LifecycleNodeResult | None],
    concurrency: LifecycleConcurrency | None = None,
) -> LifecycleSchedulerResult:
    """Run lifecycle nodes in topological order; `concurrency` runs some and `skip` skips some."""

    node_by_name: dict[str, LifecycleExecutionNode] = {node.name: node for node in nodes}
    if len(node_by_name) != len(nodes):
        raise ExecutorInputError("Lifecycle scheduler node names must be unique")
    upstream_names: dict[str, tuple[str, ...]] = _build_upstream_names(
        nodes=nodes,
        node_by_name=node_by_name,
    )
    downstream_names: dict[str, tuple[str, ...]] = _build_downstream_names(
        node_names=tuple(node.name for node in nodes),
        upstream_names=upstream_names,
    )
    progress: LifecycleProgress = LifecycleProgress(
        node_by_name=node_by_name,
        upstream_names=upstream_names,
        downstream_names=downstream_names,
        skip=skip,
    )
    while progress.ready:
        node: LifecycleExecutionNode = node_by_name[progress.ready[0]]
        skipped: LifecycleNodeResult | None = progress.skip(node)
        if skipped is not None:
            progress.complete(node=node, result=skipped)
        elif concurrency is not None and concurrency.eligible(node):
            concurrency.run(progress)
        else:
            progress.complete(node=node, result=handler(node))

    if len(progress.results) != len(nodes):
        raise ExecutorInputError("Lifecycle scheduler could not resolve all dependencies")
    return LifecycleSchedulerResult(results=tuple(progress.results))


def _build_upstream_names(
    *,
    nodes: tuple[LifecycleExecutionNode, ...],
    node_by_name: dict[str, LifecycleExecutionNode],
) -> dict[str, tuple[str, ...]]:
    upstream_names: dict[str, tuple[str, ...]] = {}
    node: LifecycleExecutionNode
    for node in nodes:
        upstream_name: str
        for upstream_name in node.upstream_names:
            if upstream_name not in node_by_name:
                raise ExecutorInputError(
                    f"Lifecycle node '{node.name}' depends on unknown node '{upstream_name}'"
                )
        upstream_names[node.name] = node.upstream_names
    return upstream_names


def _build_downstream_names(
    *, node_names: tuple[str, ...], upstream_names: dict[str, tuple[str, ...]]
) -> dict[str, tuple[str, ...]]:
    downstream: dict[str, list[str]] = {node_name: [] for node_name in node_names}
    node_name: str
    upstreams: tuple[str, ...]
    for node_name, upstreams in upstream_names.items():
        upstream_name: str
        for upstream_name in upstreams:
            downstream[upstream_name].append(node_name)
    return {node_name: tuple(names) for node_name, names in downstream.items()}
