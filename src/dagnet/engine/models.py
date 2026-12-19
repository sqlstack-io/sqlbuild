"""Dagnet engine shapes: a node's completion and the dispatch frontier it reports."""

from __future__ import annotations

from collections.abc import Callable, Iterable, Mapping
from dataclasses import dataclass


@dataclass(frozen=True)
class NodeCompletion[KeyT, ResultT]:
    """A node's result or escaped error from a worker; with `partial`, a node another ended."""

    key: KeyT
    result: ResultT | None = None
    error: BaseException | None = None
    partial: bool = False


@dataclass(frozen=True)
class SchedulerState:
    """Observable concurrent scheduler frontier state."""

    running: int
    ready: int
    waiting: int
    limit: int
    aborted: int = 0


@dataclass(frozen=True)
class EngineGraph[KeyT]:
    """The nodes a run settles and, for each, the nodes that wait for it."""

    selected: frozenset[KeyT]
    successors: Callable[[KeyT], Iterable[KeyT]]


@dataclass(frozen=True)
class EngineLimits[KeyT]:
    """How many nodes run at once, overall and in each job a node takes a place in."""

    max_concurrency: int
    job_limits: Mapping[str, int]
    node_jobs: Mapping[KeyT, tuple[str, ...]]
