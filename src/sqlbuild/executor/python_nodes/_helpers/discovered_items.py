"""The discovered item an asset node runs for: its arguments, context and placeholder failure."""

from __future__ import annotations

from collections.abc import Iterable, Mapping

from sqlbuild._native import DiscoveredPythonNode
from sqlbuild.executor.python_nodes.constants import (
    CONNECTION_PRIVATE_MEMORY_DATABASE_KEYS,
    DISCOVERED_SET_JOB_PREFIX,
    MEMORY_DATABASE,
    MIN_PARALLEL_ITEMS,
    PLAIN_NODES_LIMIT_KEY,
)
from sqlbuild.executor.python_nodes.models import DiscoveredContext, PythonNodeRuntime
from sqlbuild.executor.python_nodes.types import ExecutablePythonNode


def item_args(node: ExecutablePythonNode) -> dict[str, object] | None:
    """The arguments a discovered item's node is called with; `None` for any other node."""

    discovered: Mapping[str, object] | None = node.discovered
    if discovered is None:
        return None
    return _string_keyed(discovered.get("args"))


def discovered_context(node: ExecutablePythonNode) -> DiscoveredContext | None:
    """The item and set tags `ctx.discovered` gives a discovered item's node."""

    discovered: Mapping[str, object] | None = node.discovered
    if discovered is None or discovered.get("placeholder"):
        return None
    return DiscoveredContext(
        set=str(discovered["set"]),
        item=str(discovered["item"]),
        tags=_string_keyed(discovered.get("tags")),
    )


def placeholder_failure(node: ExecutablePythonNode) -> str | None:
    """Why the placeholder of a set that never succeeded cannot run; `None` for any other node."""

    discovered: Mapping[str, object] | None = node.discovered
    if discovered is None or not discovered.get("placeholder"):
        return None
    error: object = discovered.get("error")
    return f"never discovered: {error if error else 'no discovery has run'}"


def _string_keyed(value: object) -> dict[str, object]:
    """A saved JSON object as a dict; anything else as an empty one."""

    if not isinstance(value, Mapping):
        return {}
    return {str(key): item for key, item in value.items()}


def pool_limits(
    *, nodes: Iterable[DiscoveredPythonNode], runtime: PythonNodeRuntime
) -> dict[str, tuple[str, int]]:
    """Each pooled node's limit: an item's set and `max_parallel`, other nodes `concurrency`."""

    limits: dict[str, tuple[str, int]] = {}
    plain: bool = runtime.max_concurrency > 1 and shares_warehouse(runtime)
    node: DiscoveredPythonNode
    for node in nodes:
        discovered: Mapping[str, object] | None = (
            None if node.asset is None else node.asset.discovered
        )
        limited: tuple[str, int] | None = _parallel_set(discovered=discovered, runtime=runtime)
        if limited is not None:
            limits[node.name] = limited
        elif plain and discovered is None:
            limits[node.name] = (PLAIN_NODES_LIMIT_KEY, runtime.max_concurrency)
    return limits


def item_jobs(
    *, nodes: Iterable[DiscoveredPythonNode], runtime: PythonNodeRuntime
) -> dict[str, tuple[str, int]]:
    """Each discovered item's set job, and how many run at once: `max_parallel`, else one."""

    jobs: dict[str, tuple[str, int]] = {}
    node: DiscoveredPythonNode
    for node in nodes:
        discovered: Mapping[str, object] | None = (
            None if node.asset is None else node.asset.discovered
        )
        if discovered is None or discovered.get("placeholder"):
            continue
        set_name, limit = _parallel_set(discovered=discovered, runtime=runtime) or (
            str(discovered["set"]),
            1,
        )
        jobs[node.name] = (f"{DISCOVERED_SET_JOB_PREFIX}{set_name}", limit)
    return jobs


def _parallel_set(
    *, discovered: Mapping[str, object] | None, runtime: PythonNodeRuntime
) -> tuple[str, int] | None:
    """The set and `max_parallel` of an item that may run beside others; `None` runs serially."""

    if discovered is None or discovered.get("placeholder"):
        return None
    limit: object = discovered.get("max_parallel")
    if not isinstance(limit, int) or limit < MIN_PARALLEL_ITEMS:
        return None
    if not shares_warehouse(runtime):
        return None
    return str(discovered["set"]), limit


def shares_warehouse(runtime: PythonNodeRuntime) -> bool:
    """Whether another connection opened from the runtime's settings reaches the same warehouse."""

    key: str | None = CONNECTION_PRIVATE_MEMORY_DATABASE_KEYS.get(runtime.adapter.adapter_name)
    if key is None:
        return True
    return str(runtime.connection_config.get(key, MEMORY_DATABASE)) != MEMORY_DATABASE
