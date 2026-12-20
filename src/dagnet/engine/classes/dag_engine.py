"""Ready-queue dispatch of a node graph, serial or on a pool of worker threads."""

from __future__ import annotations

import queue
import sys
import threading
import time
from collections import deque
from collections.abc import Callable, Iterable, Iterator, Mapping
from concurrent.futures import FIRST_COMPLETED, CancelledError, Future, ThreadPoolExecutor, wait
from contextlib import contextmanager
from contextvars import copy_context
from typing import Any, cast

from dagnet.engine.constants import (
    ABANDONABLE_THREAD_PREFIX,
    CANCEL_GRACE_SECONDS,
    WORKER_THREAD_PREFIX,
)
from dagnet.engine.exceptions import EngineStateError
from dagnet.engine.main.stops_build import stops_build
from dagnet.engine.models import EngineGraph, EngineLimits, NodeCompletion, SchedulerState
from dagnet.engine.types import (
    ClaimGate,
    EngineHost,
    NodeRunner,
    SlotRecovery,
    SubworkItem,
    SubworkOutcome,
)
from dagnet.runtime.execution_limits.exceptions import ExecutionDurationLimitError
from dagnet.runtime.execution_limits.main.enforce_execution_deadline import (
    enforce_execution_deadline,
)


class DagEngine[KeyT, ResultT]:
    """Runs each node once what it waits for has ended, within slot, job and claim limits."""

    def __init__(
        self,
        *,
        host: EngineHost[KeyT, ResultT],
        runners: tuple[Mapping[str, NodeRunner[KeyT, ResultT]], Callable[[KeyT], str]],
        slots: queue.Queue[Any],
        recovery: SlotRecovery,
        graph: EngineGraph[KeyT],
        limits: EngineLimits[KeyT],
        claims: tuple[ClaimGate | None, Callable[[KeyT], str]],
        failure: type[Exception],
        abandonable: bool = False,
        on_state: Callable[[SchedulerState], None] | None = None,
    ) -> None:
        self._host: EngineHost[KeyT, ResultT] = host
        self._runners: Mapping[str, NodeRunner[KeyT, ResultT]] = runners[0]
        self._kind: Callable[[KeyT], str] = runners[1]
        self.slots: queue.Queue[Any] = slots
        self._recovery: SlotRecovery = recovery
        self.selected: frozenset[KeyT] = graph.selected
        self._successors: Callable[[KeyT], Iterable[KeyT]] = graph.successors
        self.max_concurrency: int = limits.max_concurrency
        self.job_limits: Mapping[str, int] = limits.job_limits
        self.node_jobs: Mapping[KeyT, tuple[str, ...]] = limits.node_jobs
        self.job_running: dict[str, int] = {}
        self.job_lock: threading.Lock = threading.Lock()
        self.write_claims: ClaimGate | None = claims[0]
        self._claim_key: Callable[[KeyT], str] = claims[1]
        self._failure: type[Exception] = failure
        self._abandonable: bool = abandonable
        self._pool: ThreadPoolExecutor | None = None
        self._on_state: Callable[[SchedulerState], None] | None = on_state
        self.coordinating: Callable[[KeyT], bool] = lambda key: False
        self._coordinator: NodeRunner[KeyT, ResultT] | None = None
        self.ready: deque[KeyT] = deque()
        self.in_degree: dict[KeyT, int] = {}
        self.pass_through: frozenset[KeyT] = frozenset()
        self.completed: set[KeyT] = set()
        self.in_flight: set[KeyT] = set()
        self.stop: bool = False
        self.failure_stopped: bool = False
        """A failure stopped the run, so the nodes it never reached are recorded as not run."""
        self.completion_queue: queue.Queue[NodeCompletion[KeyT, ResultT]] = queue.Queue()
        self.coordinators: set[KeyT] = set()
        self.coordinator_demand: int = 0
        self.subworkers: int = 0
        self.coordinator_lock: threading.Lock = threading.Lock()
        self.last_state: SchedulerState | None = None

    def coordinate(
        self, *, coordinating: Callable[[KeyT], bool], runner: NodeRunner[KeyT, ResultT]
    ) -> None:
        """Run the nodes `coordinating` names with `runner`, which fans out with `run_subwork`."""

        self.coordinating = coordinating
        self._coordinator = runner

    def start(self, *, waits: Mapping[KeyT, int], pass_through: frozenset[KeyT]) -> None:
        """Note how many nodes each node waits for, and the left-out nodes it waits through."""

        self.in_degree.update(waits)
        self.pass_through = pass_through

    def seed(self, order: Iterable[KeyT]) -> None:
        """Queue the nodes of `order` that have not ended and wait for nothing."""

        key: KeyT
        for key in order:
            if key in self.completed:
                continue
            if self.in_degree.get(key, 0) == 0:
                self.ready.append(key)

    def run_node(self, *, key: KeyT, slot: Any) -> ResultT:
        """Run `key` on `slot` with the runner registered for its kind."""

        return self._runners[self._kind(key)](key=key, slot=slot)

    def report_partial(self, key: KeyT) -> None:
        """Note, from any thread, that a running node finished `key`, so its readers can start."""

        self.completion_queue.put(NodeCompletion(key=key, partial=True))

    def run_serial(self) -> None:
        """Run the ready nodes one at a time on one slot, in the calling thread."""

        slot: Any = self.slots.get()
        try:
            while self.ready:
                enforce_execution_deadline()
                if self.stop:
                    break
                next_key: KeyT | None = self.take_ready_key()
                if next_key is None:
                    self.wait_for_claims()
                    continue
                key: KeyT = next_key
                with self.step(step=f"dispatching {_node_label(key)}"):
                    if self._host.holds(key):
                        self._host.record_skipped(key)
                        self.mark_complete(key)
                        continue
                    if not self._host.pre_dispatch(key):
                        self.mark_complete(key)
                        continue
                with self.step(step=f"running {_node_label(key)}", key=key):
                    result: ResultT = self.run_node(key=key, slot=slot)
                slot = self._recovery.usable(slot)
                with self.step(step=f"recording {_node_label(key)}'s result"):
                    for finished in self._partial_completions():
                        self._host.finish_partial(finished)
                    self._host.complete(key=key, result=result)
        finally:
            self.slots.put(slot)

    def run_concurrent(self) -> None:
        """Run ready nodes on a pool of worker threads until none is left or the run stops."""

        escaped: BaseException | None = None
        abandoned: bool = False
        kind: str = ABANDONABLE_THREAD_PREFIX if self._abandonable else WORKER_THREAD_PREFIX
        prefix: str = f"{kind}-{id(self)}"
        pool: ThreadPoolExecutor = ThreadPoolExecutor(
            max_workers=self.max_concurrency, thread_name_prefix=prefix
        )
        self._pool = pool
        try:
            self.report_state()
            try:
                escaped = self._dispatch_concurrently(pool)
            except self._failure as failure:
                self._record_in_flight(failure)
                raise
            except (KeyboardInterrupt, ExecutionDurationLimitError):
                abandoned = self._host.settle_after_cancel(
                    completions=self.completion_queue,
                    in_flight=self.in_flight,
                    finish=self.finish_in_flight,
                )
                raise
            self.report_state()
        finally:
            _shutdown_workers(
                pool=pool,
                prefix=prefix,
                abandoned=abandoned,
                terminating=self._host.termination_requested(),
            )
        if escaped is not None:
            raise escaped

    def _dispatch_concurrently(self, pool: ThreadPoolExecutor) -> BaseException | None:
        """Run ready nodes on `pool` until none is left; the first error that stops the run."""

        escaped: BaseException | None = None
        while self.ready or self.in_flight:
            enforce_execution_deadline()
            if self.stop and not self.in_flight:
                break

            self.update_coordinator_demand()

            with self.step(step="dispatching ready nodes"):
                self._dispatch_ready(pool)

            self.report_state()
            if not self.in_flight:
                if not self.ready or self.stop:
                    break
                self.wait_for_claims()
                continue

            try:
                completion: NodeCompletion[KeyT, ResultT] = self.completion_queue.get(
                    timeout=self._host.completion_wait(
                        in_flight=self.in_flight,
                        polling_claims=bool(self.ready and self.write_claims),
                    )
                )
            except queue.Empty:
                continue
            if completion.partial:
                with self.step(step=f"recording {_node_label(completion.key)}'s table"):
                    self._host.finish_partial(completion.key)
                continue
            self.finish_in_flight(completion.key)
            if completion.error is not None:
                self.stop = True
                self.failure_stopped = True
                if escaped is None and not stops_build(completion.error):
                    raise self._host.scheduler_failure(
                        step=f"running {_node_label(completion.key)}",
                        error=cast(Exception, completion.error),
                        key=completion.key,
                    ) from completion.error
                if escaped is None:
                    escaped = completion.error
                continue
            if completion.result is not None:
                with self.step(step=f"recording {_node_label(completion.key)}'s result"):
                    self._host.complete(key=completion.key, result=completion.result)
        return escaped

    def _dispatch_ready(self, pool: ThreadPoolExecutor) -> None:
        while self.ready and len(self.in_flight) < self.max_concurrency:
            if self.stop:
                break
            next_key: KeyT | None = self.take_ready_key()
            if next_key is None:
                break
            key: KeyT = next_key
            if self._host.holds(key):
                self._host.record_skipped(key)
                self.mark_complete(key)
                continue
            if self.coordinating(key) and any(
                not self.coordinating(candidate) and self.has_job_room(candidate)
                for candidate in self.ready
            ):
                self.ready.append(key)
                continue
            if not self._host.pre_dispatch(key):
                self.mark_complete(key)
                continue
            if self.coordinating(key):
                with self.coordinator_lock:
                    if len(self.coordinators) + self.subworkers >= self.max_concurrency:
                        self.ready.appendleft(key)
                        break
                    self.coordinators.add(key)
                self.start_in_flight(key)
                pool.submit(copy_context().run, self._coordinator_worker, key)
                continue
            self.start_in_flight(key)
            pool.submit(copy_context().run, self.worker, key)

    @contextmanager
    def step(self, *, step: str, key: KeyT | None = None) -> Iterator[None]:
        """Stop the run with the host's failure naming `step` if its own work raises."""

        try:
            yield
        except Exception as error:
            if stops_build(error):
                raise
            self.stop = True
            self.failure_stopped = True
            raise self._host.scheduler_failure(step=step, error=error, key=key) from error

    def _record_in_flight(self, failure: Exception) -> None:
        """Record the result of each node still running, so none is left without one."""

        while self.in_flight:
            completion: NodeCompletion[KeyT, ResultT] = self.completion_queue.get()
            self.finish_in_flight(completion.key)
            if completion.error is not None and not stops_build(completion.error):
                escaped: BaseException = self._host.scheduler_failure(
                    step=f"running {_node_label(completion.key)}",
                    error=cast(Exception, completion.error),
                    key=completion.key,
                )
                failure.add_note("\n".join([str(escaped), *getattr(escaped, "__notes__", ())]))
            if completion.result is None:
                continue
            try:
                self._host.complete(key=completion.key, result=completion.result)
            except Exception as error:  # noqa: BLE001 - the scheduler's first error escapes
                failure.add_note(
                    f"Recording {_node_label(completion.key)}'s result also failed: {error}"
                )

    def update_coordinator_demand(self) -> None:
        """Count the running coordinators and the queued ones whose jobs would let them start."""

        with self.coordinator_lock:
            queued_coordinators: int = sum(
                1 for key in tuple(self.ready) if self.coordinating(key) and self.has_job_room(key)
            )
            self.coordinator_demand = min(
                self.max_concurrency, len(self.coordinators) + queued_coordinators
            )

    def take_ready_key(self) -> KeyT | None:
        """Remove and return the first ready node with its claim granted and room in its jobs."""

        waiting: frozenset[str] = self.claim_waits()
        if not self.job_limits and not waiting:
            return self.ready.popleft()
        index: int
        key: KeyT
        with self.job_lock:
            for index, key in enumerate(self.ready):
                if self._host.holds(key) or (
                    self._claim_key(key) not in waiting
                    and self.jobs_have_room(self.node_jobs.get(key, ()))
                ):
                    del self.ready[index]
                    return key
        return None

    def has_job_room(self, key: KeyT) -> bool:
        """Whether `key` has its claim and room in its jobs; a node to skip never waits."""

        if self._host.holds(key):
            return True
        if self._claim_key(key) in self.claim_waits():
            return False
        with self.job_lock:
            return self.jobs_have_room(self.node_jobs.get(key, ()))

    def claim_waits(self) -> frozenset[str]:
        """The nodes other runs held at this worker's latest heartbeat; none outside a worker."""

        if self.write_claims is None:
            return frozenset()
        return frozenset(self.write_claims.waiting())

    def wait_for_claims(self) -> None:
        """Wait for another run to hand over a claim when every ready node waits for one."""

        if self.write_claims is None:
            raise EngineStateError("ready nodes cannot start without write claims")
        self.write_claims.wait()

    def jobs_have_room(self, jobs: tuple[str, ...]) -> bool:
        """Whether each of `jobs` runs fewer nodes than its limit; the caller holds `job_lock`."""

        return all(self.job_running.get(job, 0) < self.job_limits[job] for job in jobs)

    def add_job_running(self, *, jobs: tuple[str, ...], change: int) -> None:
        """Count `change` more running nodes in each of `jobs`; the caller holds `job_lock`."""

        job: str
        for job in jobs:
            self.job_running[job] = self.job_running.get(job, 0) + change

    def start_in_flight(self, key: KeyT) -> None:
        self.in_flight.add(key)
        with self.job_lock:
            self.add_job_running(jobs=self.node_jobs.get(key, ()), change=1)

    def finish_in_flight(self, key: KeyT) -> None:
        if key not in self.in_flight:
            return
        self.in_flight.discard(key)
        with self.job_lock:
            self.add_job_running(jobs=self.node_jobs.get(key, ()), change=-1)

    def report_state(self) -> None:
        if self._on_state is None:
            return
        unresolved_count: int = len(self.selected.difference(self.completed))
        stopped: bool = self.stop and not self.in_flight
        state: SchedulerState = SchedulerState(
            running=len(self.in_flight),
            ready=0 if stopped else len(self.ready),
            waiting=(
                0 if stopped else max(0, unresolved_count - len(self.in_flight) - len(self.ready))
            ),
            limit=self.max_concurrency,
            aborted=unresolved_count if stopped else 0,
        )
        if state == self.last_state:
            return
        self.last_state = state
        self._on_state(state)

    def worker(self, key: KeyT) -> None:
        """Run `key` on a pooled slot and queue its completion; runs on a worker thread."""

        self._complete_on_slot(key=key, run=lambda slot: self.run_node(key=key, slot=slot))

    def _coordinator_worker(self, key: KeyT) -> None:
        self._complete_on_slot(key=key, run=lambda slot: self._run_coordinator(key=key, slot=slot))

    def _run_coordinator(self, *, key: KeyT, slot: Any) -> ResultT:
        try:
            return cast(NodeRunner[KeyT, ResultT], self._coordinator)(key=key, slot=slot)
        finally:
            with self.coordinator_lock:
                self.coordinators.discard(key)

    def _complete_on_slot(self, *, key: KeyT, run: Callable[[Any], ResultT]) -> None:
        slot: Any = self.slots.get()
        try:
            try:
                result: ResultT = run(slot)
            except BaseException as exc:
                self.completion_queue.put(NodeCompletion(key=key, error=exc))
            else:
                self.completion_queue.put(NodeCompletion(key=key, result=result))
        finally:
            self.slots.put(slot)

    def mark_complete(self, key: KeyT) -> None:
        """Mark a key complete and enqueue what becomes ready, passing through left-out nodes."""

        self.completed.add(key)
        self._host.release_claims((key,))
        passed: list[KeyT] = [key]
        while passed:
            after: KeyT = passed.pop()
            for neighbor in self._successors(after):
                if neighbor not in self.pass_through and (
                    neighbor in self.completed or neighbor not in self.selected
                ):
                    continue
                self.in_degree[neighbor] = self.in_degree.get(neighbor, 1) - 1
                if self.in_degree[neighbor] <= 0:
                    through: bool = neighbor in self.pass_through
                    (passed if through else self.ready).append(neighbor)

    def run_subwork[ItemT: SubworkItem, OutcomeT: SubworkOutcome](
        self,
        *,
        key: KeyT,
        slot: Any,
        items: tuple[ItemT, ...],
        concurrency: int,
        execute: Callable[[ItemT, Any], OutcomeT],
        prepare: Callable[[Any], None] | None = None,
    ) -> tuple[OutcomeT, ...]:
        """Run `key`'s `items` on `slot` and on up to `concurrency - 1` reserved sub-slots."""

        if not items:
            return ()
        jobs: tuple[str, ...] = self.node_jobs.get(key, ())
        subworker_limit: int = max(0, concurrency - 1)
        if subworker_limit == 0:
            return tuple(execute(item, slot) for item in items)
        pool: ThreadPoolExecutor = cast(ThreadPoolExecutor, self._pool)
        results: dict[int, OutcomeT] = {}
        pending: deque[ItemT] = deque(items)
        in_flight: dict[Future[OutcomeT], ItemT] = {}

        def submit_one() -> tuple[Future[OutcomeT], ItemT]:
            item: ItemT = pending.popleft()
            try:
                future: Future[OutcomeT] = cast(
                    Future[OutcomeT],
                    pool.submit(
                        copy_context().run,
                        self._run_subwork_item,
                        jobs=jobs,
                        prepare=prepare,
                        item=item,
                        execute=execute,
                    ),
                )
            except BaseException:
                self.release_subslot(jobs)
                raise
            return future, item

        submitted_future: Future[OutcomeT]
        submitted_item: ItemT
        while len(pending) > 1 and len(in_flight) < subworker_limit and self.reserve_subslot(jobs):
            submitted_future, submitted_item = submit_one()
            in_flight[submitted_future] = submitted_item
        coordinator_item: ItemT = pending.popleft()
        try:
            coordinator_result: OutcomeT = execute(coordinator_item, slot)
        except BaseException:
            self._cancel_subwork(futures=tuple(in_flight), jobs=jobs)
            _ = wait(tuple(in_flight))
            raise
        results[coordinator_item.index] = coordinator_result
        failed: bool = coordinator_result.failure is not None
        if failed:
            self._cancel_subwork(futures=tuple(in_flight), jobs=jobs)
        first_exception: BaseException | None = None
        while in_flight:
            completed, _ = wait(tuple(in_flight), return_when=FIRST_COMPLETED)
            for future in completed:
                item: ItemT = in_flight.pop(future)
                try:
                    outcome: OutcomeT = future.result()
                except CancelledError:
                    continue
                except BaseException as exc:
                    if first_exception is None:
                        first_exception = exc
                    failed = True
                    self._cancel_subwork(futures=tuple(in_flight), jobs=jobs)
                    continue
                results[item.index] = outcome
                if outcome.failure is not None:
                    failed = True
                    self._cancel_subwork(futures=tuple(in_flight), jobs=jobs)
            while (
                not failed
                and pending
                and len(in_flight) < subworker_limit
                and self.reserve_subslot(jobs)
            ):
                submitted_future, submitted_item = submit_one()
                in_flight[submitted_future] = submitted_item
        if first_exception is not None:
            raise first_exception
        while not failed and pending:
            item = pending.popleft()
            outcome = execute(item, slot)
            results[item.index] = outcome
            failed = outcome.failure is not None
        return tuple(results[index] for index in sorted(results))

    def _run_subwork_item[ItemT: SubworkItem, OutcomeT: SubworkOutcome](
        self,
        *,
        jobs: tuple[str, ...],
        prepare: Callable[[Any], None] | None,
        item: ItemT,
        execute: Callable[[ItemT, Any], OutcomeT],
    ) -> OutcomeT:
        slot: Any = self.slots.get()
        try:
            if prepare is not None:
                prepare(slot)
            outcome: OutcomeT = execute(item, slot)
        except Exception:
            self._recovery.check_before_reuse(slot)
            raise
        else:
            if outcome.failure is not None:
                self._recovery.check_before_reuse(slot)
            return outcome
        finally:
            try:
                self.slots.put(slot)
            finally:
                self.release_subslot(jobs)

    def reserve_subslot(self, jobs: tuple[str, ...]) -> bool:
        """Take a sub-slot, and one in each of its coordinator's jobs, if all are free."""

        with self.coordinator_lock:
            if (
                max(len(self.coordinators), self.coordinator_demand) + self.subworkers
                >= self.max_concurrency
            ):
                return False
            with self.job_lock:
                if not self.jobs_have_room(jobs):
                    return False
                self.add_job_running(jobs=jobs, change=1)
            self.subworkers += 1
            return True

    def release_subslot(self, jobs: tuple[str, ...]) -> None:
        with self.coordinator_lock:
            self.subworkers -= 1
            with self.job_lock:
                self.add_job_running(jobs=jobs, change=-1)

    def _cancel_subwork(self, *, futures: tuple[Future[Any], ...], jobs: tuple[str, ...]) -> None:
        for future in futures:
            if not future.cancelled() and future.cancel():
                self.release_subslot(jobs)

    def _partial_completions(self) -> Iterator[KeyT]:
        """Each node a running node finished early in a serial run."""

        while True:
            try:
                completion: NodeCompletion[KeyT, ResultT] = self.completion_queue.get_nowait()
            except queue.Empty:
                return
            if completion.partial:
                yield completion.key


def _node_label(key: object) -> str:
    resource_type: object = getattr(key, "resource_type", None)
    name: object = getattr(key, "name", key)
    return str(name) if resource_type is None else f"{resource_type}:{name}"


def _shutdown_workers(
    *, pool: ThreadPoolExecutor, prefix: str, abandoned: bool, terminating: bool
) -> None:
    """Bound the SIGTERM join and keep live workers' slots open until exit."""

    pool.shutdown(wait=not (abandoned or terminating), cancel_futures=abandoned or terminating)
    if not terminating or abandoned:
        return
    deadline: float = time.monotonic() + CANCEL_GRACE_SECONDS
    for worker in threading.enumerate():
        if not worker.name.startswith(f"{prefix}_"):
            continue
        worker.join(timeout=max(0.0, deadline - time.monotonic()))
        if worker.is_alive():
            worker.name = f"{ABANDONABLE_THREAD_PREFIX}-{worker.name}"
            _ = sys.stderr.write(
                "Stopped waiting for a cancelled build worker; its work may still be running.\n"
            )
