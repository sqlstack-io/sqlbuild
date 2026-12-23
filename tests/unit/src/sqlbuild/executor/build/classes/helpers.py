"""Drive the build scheduler's job-limited dispatch with stub workers that record concurrency."""

from __future__ import annotations

import threading
import time
from collections.abc import Callable, Iterator, Mapping
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from queue import Queue
from types import SimpleNamespace
from typing import Any, cast

from dagnet.engine.classes.dag_engine import DagEngine
from dagnet.engine.models import EngineGraph, EngineLimits, NodeCompletion
from dagnet.runtime.execution_limits.classes.connection_recovery import ConnectionRecovery

from sqlbuild._native import (
    BuildVerdicts,
    CompiledObjectKey,
    CompiledResourceType,
    NodeOutcome,
    build_downstream_deps,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.build.classes.build_scheduler import BuildScheduler
from sqlbuild.executor.build.exceptions import BuildSchedulerError
from sqlbuild.executor.run.models import BatchWindow, MicrobatchPhaseOutcome, ModelExecutionResult
from sqlbuild.executor.scheduling.classes.session_warehouses import SessionWarehouses
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.executor.testing.types import SqlTestOutcome
from tests.unit.src.sqlbuild.executor.build.classes._test_types import (
    ClaimReleaseBuildTestCase,
    HeldReaderClaimsTestCase,
    JobLimitedBuildTestCase,
    SubworkerReservationTestCase,
)
from tests.unit.src.sqlbuild.executor.scheduling.classes.helpers import RecordingWarehouseAdapter

# How long each stub node runs, long enough for the loop to start every node it may.
_NODE_SECONDS: float = 0.05
_ALL_NODES: str = "*"
# How long the slow node waits for the build's first claim release before finishing anyway.
_SLOW_NODE_GRACE_SECONDS: float = 5.0
_STATUS_WHEN_FAILING: dict[bool, ExecutionStatus] = {
    True: ExecutionStatus.FAILED,
    False: ExecutionStatus.SUCCESS,
}
_OUTCOME_WHEN_FAILING: dict[bool, NodeOutcome] = {
    True: NodeOutcome.FAILED,
    False: NodeOutcome.SUCCEEDED,
}


def model_key(name: str) -> CompiledObjectKey:
    """The key of model `name`."""

    return CompiledObjectKey(resource_type=CompiledResourceType.MODEL, name=name)


def verdicts_for(
    upstream: dict[CompiledObjectKey, tuple[CompiledObjectKey, ...]],
) -> BuildVerdicts:
    """The real verdicts over a plan of only these nodes and edges."""

    plan: SimpleNamespace = SimpleNamespace(
        upstream_deps=upstream,
        execution_order=tuple(upstream),
        test_entries=(),
        source_load_entries=(),
        load_entries=(),
        audit_gates={},
    )
    return BuildVerdicts.for_plan(cast(Any, plan))


def bare_engine(
    *,
    host: Any,
    job_limits: dict[str, int],
    node_jobs: dict[str, tuple[str, ...]],
    max_concurrency: int,
) -> DagEngine[CompiledObjectKey, Any]:
    """An engine over `host` with no runners, for driving its dispatch with stub workers."""

    return DagEngine[CompiledObjectKey, Any](
        host=host,
        runners=({}, str),
        slots=Queue(),
        recovery=cast(Any, ConnectionRecovery(adapter=cast(Any, None), connect=object)),
        graph=EngineGraph(
            selected=frozenset(),
            successors=lambda key: host._end_audits.after(key=key, deps=host._plan.downstream_deps),
        ),
        limits=EngineLimits(
            max_concurrency=max_concurrency,
            job_limits=job_limits,
            node_jobs={model_key(name): jobs for name, jobs in node_jobs.items()},
        ),
        claims=(None, lambda key: f"{key.resource_type}:{key.name}"),
        failure=BuildSchedulerError,
    )


def bare_scheduler(
    *,
    job_limits: dict[str, int] | None = None,
    node_jobs: dict[str, tuple[str, ...]] | None = None,
    max_concurrency: int = 1,
) -> Any:
    """A scheduler with only its engine and the host state dispatch reads."""

    scheduler: Any = object.__new__(BuildScheduler)
    scheduler._verdicts = verdicts_for({})
    scheduler._session_warehouses = None
    scheduler._node_warehouses = {}
    scheduler._python_nodes = None
    scheduler._engine = bare_engine(
        host=scheduler,
        job_limits=job_limits or {},
        node_jobs=node_jobs or {},
        max_concurrency=max_concurrency,
    )
    return scheduler


def run_job_limited_build(
    test_case: JobLimitedBuildTestCase,
) -> tuple[dict[str, int], tuple[str, ...]]:
    """Each job's, and the whole build's, peak running nodes, and the nodes skipped."""

    scheduler: Any = bare_scheduler(
        job_limits=test_case.job_limits,
        node_jobs=test_case.node_jobs,
        max_concurrency=test_case.max_concurrency,
    )
    lock: threading.Lock = threading.Lock()
    running: dict[str, int] = {}
    peaks: dict[str, int] = {}
    finished: set[str] = set()
    skipped: list[str] = []
    scheduler._verdicts = verdicts_for(
        {
            model_key(name): tuple(map(model_key, reads))
            for name, reads in test_case.upstream.items()
        }
    )
    scheduler._engine.ready.extend(
        model_key(name)
        for name in filter(lambda node: not test_case.upstream[node], test_case.upstream)
    )

    dependents: dict[str, tuple[str, ...]] = {
        name: tuple(filter(lambda node: name in test_case.upstream[node], test_case.upstream))
        for name in test_case.upstream
    }

    def release(name: str) -> None:
        finished.add(name)
        ready: tuple[str, ...] = tuple(
            filter(lambda node: set(test_case.upstream[node]) <= finished, dependents[name])
        )
        scheduler._engine.ready.extend(model_key(node) for node in ready)

    def count(name: str, change: int) -> None:
        with lock:
            for group in (*test_case.node_jobs.get(name, ()), _ALL_NODES):
                running[group] = running.get(group, 0) + change
                peaks[group] = max(peaks.get(group, 0), running[group])

    def worker(key: CompiledObjectKey) -> None:
        count(key.name, 1)
        time.sleep(_NODE_SECONDS)
        count(key.name, -1)
        status: ExecutionStatus = _STATUS_WHEN_FAILING[key.name in test_case.failing]
        scheduler._engine.completion_queue.put(
            NodeCompletion(key=key, result=ModelExecutionResult(model_name=key.name, status=status))
        )

    def handle_completion(*, key: CompiledObjectKey, result: ModelExecutionResult) -> None:
        scheduler._verdicts.record(key, _OUTCOME_WHEN_FAILING[key.name in test_case.failing])
        release(key.name)

    def mark_complete(key: CompiledObjectKey) -> None:
        scheduler._verdicts.record(key, NodeOutcome.NOT_RUN)
        release(key.name)

    scheduler._engine.worker = worker
    scheduler.complete = handle_completion
    scheduler._engine.mark_complete = mark_complete
    scheduler.record_skipped = lambda key: skipped.append(key.name)
    scheduler.pre_dispatch = lambda _key: True
    scheduler._engine.coordinating = lambda _key: False
    scheduler._engine.report_state = lambda: None
    scheduler._engine.run_concurrent()
    return (
        {group: peaks.get(group, 0) for group in test_case.expected_peaks},
        tuple(sorted(skipped)),
    )


class _RecordingClaims:
    """Write claims that grant every node and note, per node, whether the slow node was running."""

    def __init__(self, slow_done: threading.Event) -> None:
        self.slow_done: threading.Event = slow_done
        self.released: dict[str, bool] = {}
        self.first_release: threading.Event = threading.Event()
        self.lock: threading.Lock = threading.Lock()

    def waiting(self) -> set[str]:
        return set()

    def wait(self) -> None:
        raise AssertionError("no node waits for a claim")

    def release(self, node_keys: list[str]) -> None:
        with self.lock:
            running: bool = not self.slow_done.is_set()
            for node in node_keys:
                self.released.setdefault(node, running)
        self.first_release.set()


def _no_pause() -> None:
    """A node that finishes at once."""


def _raise(error: Exception | None) -> None:
    """Raise `error`, as a failing completion callback does."""

    raise cast(Exception, error)


def run_claim_release_build(test_case: ClaimReleaseBuildTestCase) -> dict[str, bool]:
    """Each node whose claim the build released, and whether the slow node was running then."""

    upstream: dict[CompiledObjectKey, tuple[CompiledObjectKey, ...]] = {
        model_key(name): tuple(map(model_key, reads)) for name, reads in test_case.upstream.items()
    }
    downstream: dict[CompiledObjectKey, tuple[CompiledObjectKey, ...]] = {
        key: tuple(filter(lambda node: key in upstream[node], upstream)) for key in upstream
    }
    scheduler: Any = bare_scheduler(job_limits={}, node_jobs={}, max_concurrency=4)
    slow_done: threading.Event = threading.Event()
    claims: _RecordingClaims = _RecordingClaims(slow_done)
    scheduler._plan = SimpleNamespace(
        upstream_deps=upstream,
        downstream_deps=downstream,
        existing_model_names=test_case.existing_models,
    )
    settled: frozenset[str] = test_case.ingress_loaded | test_case.ingress_skipped
    selected: frozenset[CompiledObjectKey] = frozenset(upstream) - {
        *map(model_key, test_case.left_out)
    }
    scheduler._selected_execution_keys = scheduler._engine.selected = selected
    scheduler._engine.completed = set(map(model_key, settled))
    scheduler._verdicts = verdicts_for(upstream)
    for name in test_case.ingress_skipped:
        scheduler._verdicts.record(model_key(name), NodeOutcome.NOT_RUN)
    scheduler._unbuilt_keys = set(scheduler._verdicts.unbuilt())
    scheduler._model_results = []
    scheduler._on_node_complete = None
    scheduler._fail_fast = False
    scheduler._engine.write_claims = claims
    scheduler._end_audit_reads = frozenset(map(model_key, test_case.end_audit_reads))
    scheduler._engine.in_degree = {}
    scheduler._compute_in_degrees()
    scheduler._engine.ready.extend(
        filter(
            lambda key: (
                key in selected and key.name not in settled and not scheduler._engine.in_degree[key]
            ),
            upstream,
        )
    )

    def finish_slow() -> None:
        _ = claims.first_release.wait(_SLOW_NODE_GRACE_SECONDS)
        slow_done.set()

    pauses: dict[str, Callable[[], None]] = {test_case.slow: finish_slow}

    def worker(key: CompiledObjectKey) -> None:
        pauses.get(key.name, _no_pause)()
        status: ExecutionStatus = _STATUS_WHEN_FAILING[key.name == test_case.failing]
        scheduler._engine.completion_queue.put(
            NodeCompletion(key=key, result=ModelExecutionResult(model_name=key.name, status=status))
        )

    scheduler._engine.worker = worker
    scheduler.record_skipped = lambda _key: None
    scheduler.pre_dispatch = lambda _key: True
    scheduler._engine.coordinating = lambda _key: False
    scheduler._engine.report_state = lambda: None
    scheduler._release_settled_claims()
    scheduler._engine.run_concurrent()
    return {node.removeprefix("model:"): running for node, running in claims.released.items()}


def claims_while_held_reader_runs(
    test_case: HeldReaderClaimsTestCase,
) -> tuple[tuple[str, ...], tuple[str, ...]]:
    """The claims a worker build gives up while its held-back reader runs, then once it ends."""

    upstream: dict[CompiledObjectKey, tuple[CompiledObjectKey, ...]] = {
        model_key(name): tuple(map(model_key, reads)) for name, reads in test_case.upstream.items()
    }
    reader: CompiledObjectKey = model_key(test_case.reader)
    released: list[str] = []
    scheduler: Any = bare_scheduler(job_limits={}, node_jobs={}, max_concurrency=4)
    scheduler._engine.write_claims = SimpleNamespace(release=released.extend, waiting=set)
    scheduler._plan = SimpleNamespace(
        upstream_deps=upstream,
        downstream_deps=build_downstream_deps(upstream),
        existing_model_names=frozenset(),
    )
    scheduler._selected_execution_keys = scheduler._engine.selected = frozenset(
        map(model_key, test_case.selected)
    )
    scheduler._verdicts = verdicts_for(upstream)
    scheduler._unbuilt_keys = set()
    scheduler._end_audit_reads = frozenset()
    scheduler._engine.in_degree = {}
    scheduler._compute_in_degrees()
    for key in sorted(scheduler._selected_execution_keys - {reader}):
        scheduler._engine.completed.add(key)
        scheduler.release_claims((key,))
    scheduler._engine.in_flight = {reader}
    scheduler.release_claims(
        scheduler._verdicts.record(model_key(test_case.failing), NodeOutcome.FAILED)
    )
    while_running: tuple[str, ...] = tuple(sorted(released))
    scheduler._engine.in_flight = set()
    scheduler._engine.completed.add(reader)
    scheduler.release_claims((reader,))
    return while_running, tuple(sorted(released))


def run_build_whose_node_raises(
    error: BaseException,
    *,
    recording_error: Exception | None = None,
    resource_type: CompiledResourceType = CompiledResourceType.MODEL,
) -> tuple[type[BaseException], list[tuple[str, ExecutionStatus, str | None, int | None]]]:
    """What escapes a build whose one node raises `error`, and each node result it then records."""

    scheduler: Any = bare_scheduler(job_limits={}, node_jobs={}, max_concurrency=2)
    recorded: list[tuple[str, ExecutionStatus, str | None, int | None]] = []
    scheduler._plan = source_plan("orders")
    scheduler._engine.ready.append(node_key(resource_type=resource_type, name="orders"))

    def worker(key: CompiledObjectKey) -> None:
        try:
            raise error
        except BaseException as raised:  # noqa: BLE001 - the worker hands every error back
            scheduler._engine.completion_queue.put(NodeCompletion(key=key, error=raised))

    def handle_completion(*, key: CompiledObjectKey, result: Any) -> None:
        recorded.append((key.name, result.status, result.error_message, result.rows_affected))
        {None: _no_pause}.get(recording_error, partial(_raise, recording_error))()

    scheduler._engine.worker = worker
    scheduler.complete = handle_completion
    scheduler.pre_dispatch = lambda _key: True
    scheduler._engine.coordinating = lambda _key: False
    scheduler._engine.report_state = lambda: None
    try:
        scheduler._engine.run_concurrent()
    except BaseException as escaped:  # noqa: BLE001 - the test reports what escaped
        return type(escaped), recorded
    raise AssertionError("the build swallowed the node's error")


def run_build_whose_recording_fails_mid_flight() -> tuple[
    BaseException, list[tuple[str, ExecutionStatus]], set[CompiledObjectKey]
]:
    """Run `orders` and `customers` together, with recording `orders`' result raising while
    `customers` still runs: what escapes, each result recorded, and the nodes left in flight."""

    scheduler: Any = bare_scheduler(job_limits={}, node_jobs={}, max_concurrency=2)
    recorded: list[tuple[str, ExecutionStatus]] = []
    orders_handled: threading.Event = threading.Event()
    scheduler._engine.ready.extend((model_key("orders"), model_key("customers")))

    def worker(key: CompiledObjectKey) -> None:
        _ = {"customers": orders_handled.wait}.get(key.name, orders_handled.is_set)()
        scheduler._engine.completion_queue.put(
            NodeCompletion(
                key=key,
                result=ModelExecutionResult(model_name=key.name, status=ExecutionStatus.SUCCESS),
            )
        )

    def fail_recording() -> None:
        orders_handled.set()
        raise RuntimeError("heartbeat lost")

    def handle_completion(*, key: CompiledObjectKey, result: Any) -> None:
        def record() -> None:
            recorded.append((key.name, result.status))

        {"orders": fail_recording}.get(key.name, record)()

    scheduler._engine.worker = worker
    scheduler.complete = handle_completion
    scheduler.pre_dispatch = lambda _key: True
    scheduler._engine.coordinating = lambda _key: False
    scheduler._engine.report_state = lambda: None
    try:
        scheduler._engine.run_concurrent()
    except BaseException as escaped:  # noqa: BLE001 - the test reports what escaped
        return escaped, recorded, set(scheduler._engine.in_flight)
    raise AssertionError("the build went on after its own bookkeeping failed")


def reserve_subworkers(test_case: SubworkerReservationTestCase) -> tuple[int, tuple[bool, ...]]:
    """The coordinator demand with the queued coordinators, then each reservation's outcome."""

    queued: dict[str, tuple[str, ...]] = {
        f"queued_{index}": jobs for index, jobs in enumerate(test_case.queued_coordinator_jobs)
    }
    scheduler: Any = bare_scheduler(
        job_limits=test_case.job_limits,
        node_jobs={"coordinator": test_case.coordinator_jobs, **queued},
        max_concurrency=test_case.max_concurrency,
    )
    scheduler._engine.job_running = dict(test_case.job_running)
    scheduler._engine.coordinators = {model_key("coordinator")}
    scheduler._engine.ready.extend(model_key(name) for name in queued)
    scheduler._engine.coordinating = lambda _key: True
    scheduler._engine.update_coordinator_demand()
    reservations: tuple[bool, ...] = tuple(
        scheduler._engine.reserve_subslot(test_case.coordinator_jobs)
        for _ in test_case.expected_reservations
    )
    return scheduler._engine.coordinator_demand, reservations


def node_key(*, resource_type: CompiledResourceType, name: str) -> CompiledObjectKey:
    """The key of node `name` of `resource_type`."""

    return CompiledObjectKey(resource_type=resource_type, name=name)


def failed_node_result(result: Any) -> tuple[bool, str | None]:
    """Whether a node result of any kind reports failure, and its error message."""

    return (
        getattr(result, "status", None) == ExecutionStatus.FAILED
        or getattr(result, "outcome", None) == SqlTestOutcome.ERROR,
        getattr(result, "error_message", None),
    )


def source_plan(name: str) -> SimpleNamespace:
    """A plan with only source `name`'s entry, as a failed load result reads it."""

    return SimpleNamespace(
        source_map={name: SimpleNamespace(name=name, loader=None, table=None, meta={})}
    )


def warehouse_scheduler(adapter: RecordingWarehouseAdapter) -> Any:
    """A scheduler with only the state warehouse switching and sub-worker slots read."""

    scheduler: Any = bare_scheduler(job_limits={}, node_jobs={}, max_concurrency=2)
    scheduler._session_warehouses = SessionWarehouses(
        adapter=cast(BaseAdapter, adapter), home="BUILD_WH"
    )
    scheduler._engine.subworkers = 1
    return scheduler


def _intermediate_reads(index: int) -> tuple[str, ...]:
    staging: tuple[str, ...] = tuple(f"stg{(index * 7 + read) % 3000}" for read in range(5))
    earlier: tuple[str, ...] = tuple(f"int{other}" for other in range(max(0, index - 2), index))
    return (*staging, *earlier)


def _mart_reads(index: int) -> tuple[str, ...]:
    return tuple(f"int{(index * 13 + read * 101) % 4000}" for read in range(5))


def wide_left_out_layer() -> tuple[dict[str, tuple[str, ...]], frozenset[str]]:
    """3,000 selected staging models, 4,000 left-out intermediates, 3,000 selected marts."""

    staging: dict[str, tuple[str, ...]] = {f"stg{index}": () for index in range(3000)}
    intermediates: dict[str, tuple[str, ...]] = {
        f"int{index}": _intermediate_reads(index) for index in range(4000)
    }
    marts: dict[str, tuple[str, ...]] = {
        f"mart{index}": _mart_reads(index) for index in range(3000)
    }
    return staging | intermediates | marts, frozenset((*staging, *marts))


def left_out_hub_chain() -> tuple[dict[str, tuple[str, ...]], frozenset[str]]:
    """4,999 selected roots into a left-out hub and a 2,500-link left-out chain, each link read."""

    roots: dict[str, tuple[str, ...]] = {f"root{index}": () for index in range(4999)}
    links: dict[str, tuple[str, ...]] = {"link0": ("hub",)} | {
        f"link{index}": (f"link{index - 1}",) for index in range(1, 2500)
    }
    readers: dict[str, tuple[str, ...]] = {
        f"reader{index}": (f"link{index}",) for index in range(2500)
    }
    return roots | {"hub": tuple(roots)} | links | readers, frozenset((*roots, *readers))


def drain_selected_build(
    graph: tuple[dict[str, tuple[str, ...]], frozenset[str]],
    ended: frozenset[str] = frozenset(),
) -> tuple[int, tuple[str, ...]]:
    """How many nodes are ready at the start, and the order they run when each ends at once."""

    ready_at_start, dispatched, _reads = _drain(graph, ended)
    return ready_at_start, dispatched


def drain_counting_reads(
    graph: tuple[dict[str, tuple[str, ...]], frozenset[str]],
) -> tuple[int, int, int]:
    """How many nodes are ready at the start, how many run, and the dependency reads it took."""

    ready_at_start, dispatched, reads = _drain(graph, frozenset())
    return ready_at_start, len(dispatched), reads


def graph_size(graph: tuple[dict[str, tuple[str, ...]], frozenset[str]]) -> int:
    """How many nodes and edges `graph` has."""

    return len(graph[0]) + sum(map(len, graph[0].values()))


class _CountedDeps(Mapping[CompiledObjectKey, tuple[CompiledObjectKey, ...]]):
    """Dependency lists that count each lookup, and each dependency it returns, as reads."""

    def __init__(self, deps: Mapping[CompiledObjectKey, tuple[CompiledObjectKey, ...]]) -> None:
        self._deps: Mapping[CompiledObjectKey, tuple[CompiledObjectKey, ...]] = deps
        self.reads: int = 0

    def __getitem__(self, key: CompiledObjectKey) -> tuple[CompiledObjectKey, ...]:
        self.reads += 1
        found: tuple[CompiledObjectKey, ...] = self._deps[key]
        self.reads += len(found)
        return found

    def __iter__(self) -> Iterator[CompiledObjectKey]:
        return iter(self._deps)

    def __len__(self) -> int:
        return len(self._deps)


def _drain(
    graph: tuple[dict[str, tuple[str, ...]], frozenset[str]], ended: frozenset[str]
) -> tuple[int, tuple[str, ...], int]:
    names, selected = graph
    deps: dict[CompiledObjectKey, tuple[CompiledObjectKey, ...]] = {
        model_key(name): tuple(map(model_key, reads)) for name, reads in names.items()
    }
    upstream: _CountedDeps = _CountedDeps(deps)
    downstream: _CountedDeps = _CountedDeps(build_downstream_deps(deps))
    scheduler: Any = bare_scheduler(job_limits={}, node_jobs={}, max_concurrency=1)
    scheduler._plan = SimpleNamespace(
        upstream_deps=upstream,
        downstream_deps=downstream,
        execution_order=tuple(map(model_key, filter(selected.__contains__, names))),
    )
    scheduler._selected_execution_keys = scheduler._engine.selected = frozenset(
        scheduler._plan.execution_order
    )
    scheduler._engine.completed = set(map(model_key, ended))
    scheduler.release_claims = lambda _keys: None
    scheduler._compute_in_degrees()
    scheduler._seed_ready_queue()
    ready_at_start: int = len(scheduler._engine.ready)
    dispatched: list[str] = []
    while scheduler._engine.ready:
        key: CompiledObjectKey = scheduler._engine.ready.popleft()
        dispatched.append(key.name)
        scheduler._engine.mark_complete(key)
    return ready_at_start, tuple(dispatched), upstream.reads + downstream.reads


def run_subwork(
    engine: Any,
    *,
    pool: ThreadPoolExecutor,
    batches: tuple[BatchWindow, ...],
    concurrency: int,
    execute: Any,
) -> tuple[MicrobatchPhaseOutcome, ...]:
    """Run coordinator `orders`' batches on `pool`, as the engine does mid-build."""

    engine._pool = pool
    return engine.run_subwork(
        key=model_key("orders"),
        slot="coordinator",
        items=batches,
        concurrency=concurrency,
        execute=execute,
    )
