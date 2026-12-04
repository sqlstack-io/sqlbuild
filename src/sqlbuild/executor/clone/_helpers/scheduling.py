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
        isinstance(entry, ModelPlanEntry)
        and entry.materialization_type == MaterializationType.VIEW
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

    order: dict[CompiledObjectKey, int] = {entry.key: index for index, entry in enumerate(entries)}
    by_key: dict[CompiledObjectKey, CloneEntry] = {entry.key: entry for entry in entries}
    waiting: dict[CompiledObjectKey, int] = {}
    dependents: dict[CompiledObjectKey, list[CompiledObjectKey]] = defaultdict(list)
    after_sources: list[CompiledObjectKey] = []
    sources_left: int = sum(isinstance(entry, CloneSourcePlanEntry) for entry in entries)
    ready: list[tuple[int, CompiledObjectKey]] = []
    entry: CloneEntry
    for entry in entries:
        reads: set[CompiledObjectKey] = (
            {
                dependency
                for dependency in inputs.upstream_deps.get(entry.key, ())
                if order.get(dependency, len(entries)) < order[entry.key]
            }
            if reads_inputs(entry)
            else set()
        )
        waiting[entry.key] = len(reads)
        dependency: CompiledObjectKey
        for dependency in reads:
            dependents[dependency].append(entry.key)
        if reads:
            continue
        if isinstance(entry, CloneSourcePlanEntry) or sources_left == 0:
            heapq.heappush(ready, (order[entry.key], entry.key))
        else:
            after_sources.append(entry.key)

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

    def complete(entry: CloneEntry, result: CloneItemResult) -> None:
        nonlocal sources_left
        finished(entry, result)
        dependent: CompiledObjectKey
        for dependent in dependents.pop(entry.key, ()):
            waiting[dependent] -= 1
            if waiting[dependent] == 0 and (
                sources_left == 0 or isinstance(by_key[dependent], CloneSourcePlanEntry)
            ):
                heapq.heappush(ready, (order[dependent], dependent))
            elif waiting[dependent] == 0:
                after_sources.append(dependent)
        if isinstance(entry, CloneSourcePlanEntry):
            sources_left -= 1
            if sources_left == 0:
                key: CompiledObjectKey
                for key in after_sources:
                    heapq.heappush(ready, (order[key], key))
                after_sources.clear()

    try:
        while ready or in_flight:
            while ready and len(in_flight) < limit and failure is None:
                key: CompiledObjectKey = heapq.heappop(ready)[1]
                gated: CloneItemResult | None = gate(by_key[key])
                if gated is not None:
                    complete(by_key[key], gated)
                    continue
                future: Future[CloneItemResult] = pool.submit(
                    copy_context().run, on_worker, by_key[key]
                )
                in_flight[future] = by_key[key]
            if not in_flight:
                if failure is not None:
                    break
                continue
            done: set[Future[CloneItemResult]] = wait(in_flight, return_when=FIRST_COMPLETED)[0]
            for future in sorted(done, key=lambda item: order[in_flight[item].key]):
                entry = in_flight.pop(future)
                error: BaseException | None = future.exception()
                if error is not None:
                    failure = failure or error
                    continue
                if failure is None:
                    complete(entry, future.result())
    finally:
        pool.shutdown(wait=True, cancel_futures=True)
        connections.close_opened()
    if failure is not None:
        raise failure
