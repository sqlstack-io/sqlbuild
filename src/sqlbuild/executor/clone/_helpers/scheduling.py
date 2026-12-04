"""Run clone items concurrently while keeping the order that matters.

Managed sources finish before any seed, model or function starts. A view or function starts only
after the planned relations it reads have finished. Everything else runs as soon as a worker is
free, up to the clone's concurrency, each worker on its own destination connection.
"""

from __future__ import annotations

import heapq
import queue
import threading
from collections import defaultdict
from collections.abc import Callable, Sequence
from concurrent.futures import FIRST_COMPLETED, Future, ThreadPoolExecutor, wait
from contextvars import copy_context
from typing import Any

from sqlbuild._native import (
    CloneSourcePlanEntry,
    CompiledObjectKey,
    FunctionPlanEntry,
    MaterializationType,
    ModelPlanEntry,
    SeedPlanEntry,
)
from sqlbuild.executor.clone.models import CloneExecutionInput, CloneItemResult

type CloneEntry = CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry | FunctionPlanEntry


def reads_inputs(entry: CloneEntry) -> bool:
    """Whether the entry is recreated from SQL that reads other relations: a view or a function."""

    return isinstance(entry, FunctionPlanEntry) or (
        isinstance(entry, ModelPlanEntry) and entry.materialization_type == MaterializationType.VIEW
    )


class _Connections:
    """The destination connection, and one more per concurrent worker, opened when first needed."""

    def __init__(self, *, inputs: CloneExecutionInput) -> None:
        self._inputs: CloneExecutionInput = inputs
        self._free: queue.SimpleQueue[Any] = queue.SimpleQueue()
        self._free.put(inputs.destination_connection)
        self._opened: list[Any] = []
        self._lock: threading.Lock = threading.Lock()

    def take(self) -> Any:
        try:
            return self._free.get_nowait()
        except queue.Empty:
            assert self._inputs.connect is not None
            connection: Any = self._inputs.connect()
            with self._lock:
                self._opened.append(connection)
            return connection

    def give_back(self, connection: Any) -> None:
        self._free.put(connection)

    def close_opened(self) -> None:
        connection: Any
        for connection in self._opened:
            try:
                self._inputs.adapter.close(connection)
            except Exception:
                pass


class _Schedule:
    """Which entries are ready: sources first, then each entry once the inputs it reads finished."""

    def __init__(self, *, entries: Sequence[CloneEntry], inputs: CloneExecutionInput) -> None:
        self.order: dict[CompiledObjectKey, int] = {
            entry.key: index for index, entry in enumerate(entries)
        }
        self.by_key: dict[CompiledObjectKey, CloneEntry] = {entry.key: entry for entry in entries}
        self._waiting: dict[CompiledObjectKey, int] = {}
        self._dependents: dict[CompiledObjectKey, list[CompiledObjectKey]] = defaultdict(list)
        self._after_sources: list[CompiledObjectKey] = []
        self._sources_left: int = sum(isinstance(entry, CloneSourcePlanEntry) for entry in entries)
        self._ready: list[tuple[int, CompiledObjectKey]] = []
        entry: CloneEntry
        for entry in entries:
            reads: set[CompiledObjectKey] = (
                {
                    dependency
                    for dependency in inputs.upstream_deps.get(entry.key, ())
                    if self.order.get(dependency, len(entries)) < self.order[entry.key]
                }
                if reads_inputs(entry)
                else set()
            )
            self._waiting[entry.key] = len(reads)
            dependency: CompiledObjectKey
            for dependency in reads:
                self._dependents[dependency].append(entry.key)
            if not reads:
                self._release(entry.key)

    def has_ready(self) -> bool:
        return bool(self._ready)

    def next_ready(self) -> CloneEntry:
        return self.by_key[heapq.heappop(self._ready)[1]]

    def finished(self, entry: CloneEntry) -> None:
        """Release what waited on `entry`, and everything else once the last source finished."""

        dependent: CompiledObjectKey
        for dependent in self._dependents.pop(entry.key, ()):
            self._waiting[dependent] -= 1
            if self._waiting[dependent] == 0:
                self._release(dependent)
        if isinstance(entry, CloneSourcePlanEntry):
            self._sources_left -= 1
            if self._sources_left == 0:
                key: CompiledObjectKey
                for key in self._after_sources:
                    heapq.heappush(self._ready, (self.order[key], key))
                self._after_sources.clear()

    def _release(self, key: CompiledObjectKey) -> None:
        if self._sources_left == 0 or isinstance(self.by_key[key], CloneSourcePlanEntry):
            heapq.heappush(self._ready, (self.order[key], key))
        else:
            self._after_sources.append(key)


def run_clone_items(
    *,
    entries: Sequence[CloneEntry],
    inputs: CloneExecutionInput,
    gate: Callable[[CloneEntry], CloneItemResult | None],
    execute: Callable[[CloneEntry, Any], CloneItemResult],
    finished: Callable[[CloneEntry, CloneItemResult], None],
) -> None:
    """Run every entry once, calling `finished` on this thread in completion order.

    `gate` runs on this thread just before an entry would start; a result from it finishes the
    entry without running it. `execute` runs on a worker with that worker's connection. An
    exception from `execute` stops new work, lets running items finish, and is raised.
    """

    schedule: _Schedule = _Schedule(entries=entries, inputs=inputs)
    limit: int = max(1, inputs.concurrency) if inputs.connect is not None else 1
    connections: _Connections = _Connections(inputs=inputs)
    pool: ThreadPoolExecutor = ThreadPoolExecutor(max_workers=limit)
    in_flight: dict[Future[CloneItemResult], CloneEntry] = {}
    failure: BaseException | None = None

    def on_worker(entry: CloneEntry) -> CloneItemResult:
        connection: Any = connections.take()
        try:
            return execute(entry, connection)
        finally:
            connections.give_back(connection)

    try:
        while schedule.has_ready() or in_flight:
            while schedule.has_ready() and len(in_flight) < limit and failure is None:
                entry: CloneEntry = schedule.next_ready()
                gated: CloneItemResult | None = gate(entry)
                if gated is None:
                    in_flight[pool.submit(copy_context().run, on_worker, entry)] = entry
                    continue
                finished(entry, gated)
                schedule.finished(entry)
            if not in_flight:
                break
            done: set[Future[CloneItemResult]] = wait(in_flight, return_when=FIRST_COMPLETED)[0]
            future: Future[CloneItemResult]
            for future in sorted(done, key=lambda item: schedule.order[in_flight[item].key]):
                entry = in_flight.pop(future)
                error: BaseException | None = future.exception()
                if error is not None:
                    failure = failure or error
                elif failure is None:
                    finished(entry, future.result())
                    schedule.finished(entry)
    finally:
        pool.shutdown(wait=True, cancel_futures=True)
        connections.close_opened()
    if failure is not None:
        raise failure
