"""Concurrent build scheduler using ready-queue DAG dispatch."""

from __future__ import annotations

import dataclasses
import logging
import queue
import threading
import time
from collections import deque
from collections.abc import Callable, Iterable, Iterator, Mapping
from concurrent.futures import FIRST_COMPLETED, CancelledError, Future, ThreadPoolExecutor, wait
from contextlib import contextmanager
from contextvars import copy_context
from functools import partial
from itertools import chain
from pathlib import Path
from typing import Any, cast

from sqlbuild._native import (
    AuditPlanEntry,
    BuildVerdicts,
    CompiledObjectKey,
    CompiledResourceType,
    CostContext,
    DiscoveredLoaderFunction,
    FunctionPlanEntry,
    IncrementalMode,
    IncrementalStrategy,
    ModelPlanEntry,
    NodeOutcome,
    PlanAction,
    PlanOutput,
    SeedPlanEntry,
    SkipOrigin,
    SnapshotsConfig,
    SourceEntry,
    SqlTestPlanEntry,
    TableTypePlanEntry,
    WriteClaims,
    output_node_scope,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationInfo
from sqlbuild.adapter.contract.types import TablePromotionMode
from sqlbuild.compiler.python_nodes.types import SkipMode
from sqlbuild.cost.models import StatementExecutionTelemetry
from sqlbuild.diagnostics.main.diagnostics_context import diagnostics_context
from sqlbuild.diagnostics.main.log_debug_event import log_debug_event
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.auditing.main._audit_failure_message import audit_failure_message
from sqlbuild.executor.auditing.main.publish_completed_audit_results import (
    publish_completed_audit_results,
)
from sqlbuild.executor.auditing.models import AuditExecutionResult
from sqlbuild.executor.build._helpers.audit_gates import AuditGates, audit_gates
from sqlbuild.executor.build._helpers.end_audits import run_end_audits, skipped_end_audit
from sqlbuild.executor.build._helpers.indexes import build_execution_indexes, canonical_resource_id
from sqlbuild.executor.build._helpers.load_node import (
    execute_build_load_node,
    own_failure_or_recorded,
    record_build_load_result,
    verdict_load_skip,
)
from sqlbuild.executor.build._helpers.model_timeouts import (
    model_timeout_policy,
    timed_out_model_result,
)
from sqlbuild.executor.build._helpers.node_errors import (
    failed_node_result,
    node_error_reason,
    stops_build,
)
from sqlbuild.executor.build._helpers.retention import (
    apply_table_type_conversion,
    materialization_recreates_relation,
    reconcile_model_retention,
)
from sqlbuild.executor.build._helpers.scheduler import (
    _build_worker_success_completion,
    _dispatch_model,
    _model_execution_resource_kind,
    completion_wait_seconds,
    execute_build_function_node,
    execute_build_test_node,
    settle_python_steps,
    with_python_jobs,
)
from sqlbuild.executor.build._helpers.skipped_node import record_skip, skipped_node_result
from sqlbuild.executor.build._helpers.source_audits import run_pending_source_audits
from sqlbuild.executor.build._helpers.source_node import execute_build_source_node
from sqlbuild.executor.build.classes.node_progress import NodeProgress
from sqlbuild.executor.build.classes.scheduler_connection import SchedulerConnection
from sqlbuild.executor.build.constants import (
    BUILD_FUNCTION_EXCLUDED_CODE,
    BUILD_MODEL_ENTRY_MISSING_CODE,
    BUILD_UNKNOWN_RESOURCE_FAILED_CODE,
    BUILD_WORKER_FAILED_CODE,
    SCHEDULER_FAILURE_REASON,
)
from sqlbuild.executor.build.exceptions import BuildSchedulerError
from sqlbuild.executor.build.models import (
    BuildCallbacks,
    BuildCustomizations,
    BuildIndexes,
    BuildInitialState,
    BuildRuntimeParams,
    FunctionExecutionResult,
    NodeCompletion,
    SchedulerState,
    SeedExecutionResult,
    SourceAuditRunResult,
)
from sqlbuild.executor.build.types import (
    BeforeNodeWriteCallback,
    BuildNodeResult,
    ScheduledPythonNodes,
    ScheduledResult,
)
from sqlbuild.executor.custom.models import MaterializationResult
from sqlbuild.executor.functions.main._register_python_function import register_python_function
from sqlbuild.executor.functions.main._unbuilt_functions import unbuilt_functions_reason
from sqlbuild.executor.load.main._build_execution_indexes import build_load_execution_indexes
from sqlbuild.executor.load.main._resource_kind import load_resource_kind
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.migrations.main._bound_old_name_view_guard import (
    bound_old_name_view_guard,
)
from sqlbuild.executor.migrations.main._complete_old_name_views import complete_old_name_views
from sqlbuild.executor.python_nodes.constants import ABANDONABLE_THREAD_PREFIX
from sqlbuild.executor.python_nodes.main._abandoned_steps_running import abandoned_steps_running
from sqlbuild.executor.python_nodes.models import PythonNodeExecutionResult
from sqlbuild.executor.python_nodes.types import PythonIdentityRecorder
from sqlbuild.executor.run.classes.fingerprint_writes import FingerprintWrites
from sqlbuild.executor.run.classes.runtime_watermark_resolver import RuntimeWatermarkResolver
from sqlbuild.executor.run.constants import RUN_AUDIT_FAILED_CODE
from sqlbuild.executor.run.models import (
    BatchWindow,
    BoundViewGuard,
    MicrobatchBatchProgress,
    MicrobatchPhaseOutcome,
    ModelExecutionResult,
    ModelMaterializationContext,
)
from sqlbuild.executor.run.types import ExecutionPhase, MicrobatchBatchExecutor
from sqlbuild.executor.scheduling.classes.recovering_connection_pool import RecoveringConnectionPool
from sqlbuild.executor.scheduling.classes.session_warehouses import (
    SessionWarehouses,
    configured_warehouse,
    split_configured_warehouse,
    with_session_warehouse,
)
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.main._node_error_code import node_error_code
from sqlbuild.executor.scheduling.main._run_worker import run_worker_with_completion
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.executor.seed.constants import SEED_ENTRY_MISSING_CODE
from sqlbuild.executor.seed.main._execute import execute_seed
from sqlbuild.executor.testing.models import SqlTestExecutionResult
from sqlbuild.executor.testing.types import SqlTestOutcome
from sqlbuild.microbatches.classes.direct_store import (
    DirectMicrobatchEventStore,
    direct_microbatch_scope,
)
from sqlbuild.microbatches.models import MicrobatchScope
from sqlbuild.microbatches.types import MicrobatchEventStore
from sqlbuild.provider.main.runtime import ProviderContainer
from sqlbuild.runtime.contracts.types import ExecutionResourceKind, NodeStartCallback
from sqlbuild.runtime.execution_limits.classes.connection_recovery import ConnectionRecovery
from sqlbuild.runtime.execution_limits.exceptions import ExecutionDurationLimitError
from sqlbuild.runtime.execution_limits.main.enforce_execution_deadline import (
    enforce_execution_deadline,
)
from sqlbuild.runtime.execution_limits.main.item_deadline_scope import item_deadline_scope
from sqlbuild.runtime.execution_limits.types import ItemKind
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)
from sqlbuild.runtime.query_tags.main.user_query_tag_scope import user_query_tag_scope

_DEBUG_LOGGER: logging.Logger = logging.getLogger("sqlbuild.execution")


def _test_result_authored_order(*, plan: PlanOutput, result: SqlTestExecutionResult) -> int:
    entry: SqlTestPlanEntry
    for index, entry in enumerate(plan.test_entries):
        if (
            entry.source_path == result.source_path
            and entry.block_index == result.block_index
            and entry.case_index == result.case_index
        ):
            return index
    return len(plan.test_entries)


def _node_label(key: CompiledObjectKey) -> str:
    return f"{key.resource_type}:{key.name}"


def _claim_key(key: CompiledObjectKey) -> str:
    """The `kind:name` key a write claim names `key` by."""

    return f"{key.resource_type}:{key.name}"


def _resource_result_failed(result: object) -> bool:
    if isinstance(result, SqlTestExecutionResult):
        return result.outcome != SqlTestOutcome.PASS
    return getattr(result, "status", None) == ExecutionStatus.FAILED


class BuildScheduler:
    """DAG-aware scheduler that dispatches nodes as their dependencies complete."""

    _failure_stopped: bool = False
    """A failure stopped the build, so the nodes it never reached are recorded as not run."""

    _audit_gates: AuditGates = AuditGates()
    """The audits this build runs before the models they gate; none unless the plan has some."""

    def __init__(
        self,
        *,
        plan: PlanOutput,
        adapter: BaseAdapter,
        connection_config: dict[str, object],
        connections: tuple[Any, ...],
        scheduler_connection: Any,
        runtime: BuildRuntimeParams,
        callbacks: BuildCallbacks,
        customizations: BuildCustomizations,
        initial_state: BuildInitialState,
        schema_prepared: bool,
    ) -> None:
        if runtime.promotion_mode is None:
            raise ExecutorInputError("build scheduler requires a resolved promotion mode")
        self._runtime: BuildRuntimeParams = runtime
        self._progress: NodeProgress = NodeProgress(callbacks)
        self._callbacks: BuildCallbacks = self._progress.callbacks
        self._plan: PlanOutput = plan
        self._indexes: BuildIndexes = build_execution_indexes(plan)
        self._table_type_entries: dict[str, TableTypePlanEntry] = {
            entry.model_name: entry for entry in plan.table_type_entries
        }
        self._adapter: BaseAdapter = adapter
        self._connection_config, self._configured_warehouse = split_configured_warehouse(
            connection_config
        )
        self._connections: tuple[Any, ...] = connections
        self._scheduler_connection: SchedulerConnection = SchedulerConnection(
            connection=scheduler_connection, recovery=self._recovery(connection_config)
        )
        self._schema_prepared: bool = schema_prepared
        self._promotion_mode: TablePromotionMode = runtime.promotion_mode
        self._run_id: str = runtime.run_id
        self._runtime_dir: Path = runtime.runtime_dir
        self.fingerprint_writes: FingerprintWrites = FingerprintWrites()
        self._query_change_tracking: bool = (
            True if runtime.query_change_tracking is None else runtime.query_change_tracking
        )
        self._snapshots: SnapshotsConfig = runtime.snapshots or SnapshotsConfig()
        self._allow_snapshot_schema_change: bool = runtime.allow_snapshot_schema_change
        self._run_audits: bool = runtime.run_audits
        self._run_tests: bool = runtime.run_tests
        self._fail_fast: bool = runtime.fail_fast
        self._on_node_start: NodeStartCallback | None = callbacks.on_node_start
        self._on_node_complete: Callable[[object], None] | None = callbacks.on_node_complete
        self._on_progress: Callable[[str], None] | None = callbacks.on_progress
        self._before_node_write: BeforeNodeWriteCallback | None = callbacks.before_node_write
        self._custom_materializations: Mapping[str, Callable[..., MaterializationResult]] = (
            customizations.custom_materializations or {}
        )
        self._loader_functions_by_name: dict[str, DiscoveredLoaderFunction] = {
            loader.name: loader for loader in customizations.loader_functions
        }
        self._loader_ref_entries: dict[Callable[..., object], SourceEntry] = (
            build_load_execution_indexes(
                sources=tuple(plan.source_map.values()),
                loader_functions=customizations.loader_functions,
            ).loader_ref_entries
        )
        self._target: str = runtime.target
        self._effective_vars: dict[str, object] = runtime.effective_vars or {}
        self._warehouse_relations: dict[str, RelationInfo] = initial_state.warehouse_relations or {}
        self._on_sub_progress: Callable[[str], None] | None = callbacks.on_sub_progress
        self._on_batch_complete: Callable[[MicrobatchBatchProgress], None] | None = (
            callbacks.on_batch_complete
        )
        self._on_statement_complete: Callable[[StatementExecutionTelemetry], None] | None = (
            callbacks.on_statement_complete
        )
        self._use_color: bool = runtime.use_color
        self._providers: ProviderContainer | None = runtime.providers
        self._python_identity_recorder: PythonIdentityRecorder | None = (
            callbacks.python_identity_recorder
        )
        self._max_concurrency: int = len(connections)
        self._init_start_limits(runtime=runtime, python_nodes=customizations.python_nodes)
        self._node_warehouses: Mapping[CompiledObjectKey, str] = runtime.node_warehouses
        self._session_warehouses: SessionWarehouses | None = (
            SessionWarehouses(
                adapter=adapter, home=configured_warehouse(connection_config=connection_config)
            )
            if runtime.node_warehouses
            or (self._python_nodes is not None and self._python_nodes.node_warehouses)
            else None
        )
        self._verdicts: BuildVerdicts = (
            initial_state.verdicts
            if initial_state.verdicts is not None
            else BuildVerdicts.for_plan(plan)
        )
        self._unbuilt_keys: set[CompiledObjectKey] = set(self._verdicts.unbuilt())
        self._completed_keys: set[CompiledObjectKey] = set(self._verdicts.ended())
        self._in_flight: set[CompiledObjectKey] = set()
        self._microbatch_coordinators: set[CompiledObjectKey] = set()
        self._microbatch_coordinator_demand: int = 0
        self._microbatch_subworkers: int = 0
        self._microbatch_coordinator_lock = threading.Lock()
        self._watermark_resolver: RuntimeWatermarkResolver = RuntimeWatermarkResolver()
        self._ready: deque[CompiledObjectKey] = deque()
        self._stop: bool = False
        self._last_scheduler_state: SchedulerState | None = None

        self._model_results: list[ModelExecutionResult] = []
        self._seed_results: list[SeedExecutionResult] = []
        self._function_results: list[FunctionExecutionResult] = []
        self._registration_failures: dict[CompiledObjectKey, FunctionExecutionResult] = {}
        self._load_results: list[LoadExecutionResult] = list(initial_state.initial_load_results)
        self._test_results: list[SqlTestExecutionResult] = []
        self._source_audit_results: list[AuditExecutionResult] = []
        self._seed_audit_results: dict[CompiledObjectKey, tuple[AuditExecutionResult, ...]] = {}

        self._executed_source_audits: set[str] = set()
        self._failed_sources: set[str] = set()

        self._completion_queue: queue.Queue[NodeCompletion] = queue.Queue()
        self._connection_recovery: ConnectionRecovery = self._recovery(connection_config)
        self._connection_pool: queue.Queue[Any] = RecoveringConnectionPool(
            recovery=self._connection_recovery
        )

        self._in_degree: dict[CompiledObjectKey, int] = {}
        self._selected_execution_keys: frozenset[CompiledObjectKey] = frozenset(
            (*plan.execution_order, *self._audit_gates.audits)
        )

    def run(
        self,
    ) -> tuple[
        tuple[ModelExecutionResult, ...],
        tuple[SeedExecutionResult, ...],
        tuple[FunctionExecutionResult, ...],
        tuple[LoadExecutionResult, ...],
        tuple[SqlTestExecutionResult, ...],
        tuple[AuditExecutionResult, ...],
        tuple[AuditExecutionResult, ...],
    ]:
        """Execute the full build schedule and return all results."""

        self._init_connection_pool()
        self._provision_direct_microbatch_state()
        self._scheduler_connection.waiting()
        self._stop_at_start()
        self._release_settled_claims()
        self._compute_in_degrees()
        self._seed_ready_queue()

        try:
            if self._max_concurrency == 1 and self._python_nodes is None:
                self._run_serial()
            else:
                self._run_concurrent()
        finally:
            if not abandoned_steps_running():
                if self._session_warehouses is not None:
                    self._session_warehouses.restore()
                self._close_replacement_connections()

        enforce_execution_deadline()
        self._skip_remaining()
        if self._run_audits and not self._stop:
            _ = self._run_source_audits(source_keys=self._unloaded_selected_sources())

        end_audit_results: tuple[AuditExecutionResult, ...] = ()
        end_audits: tuple[AuditPlanEntry, ...] = tuple(
            audit
            for audit in self._indexes.end_audits
            if audit not in self._audit_gates.audits.values()
        )
        runnable_end_audits: tuple[AuditPlanEntry, ...] = tuple(
            audit for audit in end_audits if self._can_run_end_audit(audit=audit)
        )
        skipped_end_audits: tuple[AuditExecutionResult, ...] = ()
        if self._run_audits:
            skipped_end_audits = tuple(
                skipped_end_audit(
                    audit=audit,
                    not_run=audit.name in self._plan.audits_not_run,
                    skip_reason=self._skip_reason(audit=audit),
                    run_id=self._run_id,
                )
                for audit in end_audits
                if not self._can_run_end_audit(audit=audit)
            )
        if self._run_audits and runnable_end_audits:
            end_audit_results = run_end_audits(
                end_audits=runnable_end_audits,
                adapter=self._adapter,
                connection=self._scheduler_connection.for_use(),
                model_locations=self._plan.model_locations,
                seed_locations=self._plan.seed_locations,
                source_map=self._plan.source_map,
                run_id=self._run_id,
            )

        return (
            tuple(self._model_results),
            tuple(self._seed_results),
            (*self._function_results, *self._registration_failures.values()),
            tuple(self._load_results),
            tuple(sorted(self._test_results, key=self._test_result_order)),
            tuple(self._source_audit_results),
            (*self._gate_audit_results, *end_audit_results, *skipped_end_audits),
        )

    def _test_result_order(self, result: SqlTestExecutionResult) -> int:
        return _test_result_authored_order(plan=self._plan, result=result)

    def _provision_direct_microbatch_state(self) -> None:
        if self._runtime.microbatch_state_resolver is not None:
            return
        locations: set[tuple[str | None, str]] = {
            (entry.destination.database, entry.destination.schema)
            for entry in self._plan.model_entries
            if entry.incremental_mode == IncrementalMode.MICROBATCH
            and entry.batch_concurrency > 1
            and entry.action != PlanAction.SKIP
            and entry.destination.schema is not None
        }
        for database, schema in sorted(
            locations, key=lambda location: (location[0] or "", location[1])
        ):
            self._adapter.execute(
                connection=self._scheduler_connection.current,
                sql=self._adapter.render_create_microbatch_state_table_sql(
                    database=database, schema=schema
                ),
            )
            for index_sql in self._adapter.render_create_microbatch_state_index_sqls(
                database=database, schema=schema
            ):
                self._adapter.execute(connection=self._scheduler_connection.current, sql=index_sql)

    def _recovery(self, connection_config: dict[str, object]) -> ConnectionRecovery:
        """Recovery whose replacements carry this build's per-connection Python functions."""

        return ConnectionRecovery(
            adapter=self._adapter,
            connect=lambda: self._with_connection_functions(
                self._adapter.connect(dict(connection_config))
            ),
        )

    def post_build_connection(self, *, after_error: bool = False) -> Any:
        """The scheduler connection for the work after the nodes, probed again `after_error`."""

        if after_error:
            return self._scheduler_connection.after_error()
        return self._scheduler_connection.for_use()

    def close(self) -> None:
        """Close the connection opened to replace the scheduler connection, if one was."""

        self._scheduler_connection.close()

    def _close_replacement_connections(self) -> None:
        """Close connections opened to replace broken ones; the originals belong to the caller."""

        self._connection_recovery.close_replacements()

    def _init_connection_pool(self) -> None:
        _ = self._with_connection_functions(self._scheduler_connection.current)
        connection: Any
        for connection in self._connections:
            self._connection_pool.put(self._with_connection_functions(connection))

    def _with_connection_functions(self, connection: Any) -> Any:
        """`connection` with per-connection Python functions registered; first failures are kept."""

        entry: FunctionPlanEntry
        for entry in self._plan.connection_functions:
            result: FunctionExecutionResult = register_python_function(
                adapter=self._adapter, connection=connection, function_entry=entry
            )
            if result.status != ExecutionStatus.SUCCESS:
                _ = self._registration_failures.setdefault(entry.key, result)
        return connection

    def _compute_in_degrees(self) -> None:
        key: CompiledObjectKey
        for key in self._selected_execution_keys:
            if key in self._completed_keys:
                continue
            upstream: tuple[CompiledObjectKey, ...] = (
                *self._plan.upstream_deps.get(key, ()),
                *self._audit_gates.upstream.get(key, ()),
            )
            count: int = 0
            dep: CompiledObjectKey
            for dep in upstream:
                if dep in self._selected_execution_keys and dep not in self._completed_keys:
                    count += 1
            self._in_degree[key] = count

    def _seed_ready_queue(self) -> None:
        key: CompiledObjectKey
        for key in (*self._plan.execution_order, *self._audit_gates.audits):
            if key in self._completed_keys:
                continue
            if self._in_degree.get(key, 0) == 0:
                self._ready.append(key)

    def _release_settled_claims(self) -> None:
        """Before the build, give up what preparation settled: ingress loads and what they block."""

        self._release_claims(self._completed_keys | self._verdicts.held())

    def _run_serial(self) -> None:
        connection: Any = self._connection_pool.get()
        try:
            while self._ready:
                enforce_execution_deadline()
                if self._stop:
                    break
                next_key: CompiledObjectKey | None = self._take_ready_key()
                if next_key is None:
                    self._wait_for_claims()
                    continue
                key: CompiledObjectKey = next_key
                with self._scheduler_step(step=f"dispatching {_node_label(key)}"):
                    if self._verdicts.holds(key):
                        self._record_skipped(key)
                        self._mark_complete(key)
                        continue
                    if not self._pre_dispatch(key):
                        self._mark_complete(key)
                        continue
                with self._scheduler_step(step=f"running {_node_label(key)}", key=key):
                    result: ScheduledResult = self._execute_node(key=key, connection=connection)
                connection = self._connection_recovery.usable(connection)
                with self._scheduler_step(step=f"recording {_node_label(key)}'s result"):
                    self._handle_completion(key=key, result=result)
        finally:
            self._connection_pool.put(connection)

    def _run_concurrent(self) -> None:
        escaped: BaseException | None = None
        abandoned: bool = False
        pool: ThreadPoolExecutor = ThreadPoolExecutor(
            max_workers=self._max_concurrency,
            thread_name_prefix="" if self._python_nodes is None else ABANDONABLE_THREAD_PREFIX,
        )
        try:
            self._report_scheduler_state()
            try:
                escaped = self._dispatch_concurrently(pool)
            except BuildSchedulerError as failure:
                self._record_in_flight(failure)
                raise
            except (KeyboardInterrupt, ExecutionDurationLimitError):
                if self._python_nodes is not None:
                    abandoned = settle_python_steps(
                        python_nodes=self._python_nodes,
                        completions=self._completion_queue,
                        in_flight=self._in_flight,
                        finish=self._finish_in_flight,
                    )
                raise
            self._report_scheduler_state()
        finally:
            pool.shutdown(wait=not abandoned, cancel_futures=abandoned)
        if escaped is not None:
            raise escaped

    def _dispatch_concurrently(self, pool: ThreadPoolExecutor) -> BaseException | None:
        """Run ready nodes on `pool` until none is left; the first error that stops the build."""

        escaped: BaseException | None = None
        while self._ready or self._in_flight:
            enforce_execution_deadline()
            if self._stop and not self._in_flight:
                break

            self._update_microbatch_coordinator_demand()

            with self._scheduler_step(step="dispatching ready nodes"):
                self._dispatch_ready(pool)

            self._report_scheduler_state()
            if not self._in_flight:
                if not self._ready or self._stop:
                    break
                self._wait_for_claims()
                continue

            try:
                completion: NodeCompletion = self._completion_queue.get(
                    timeout=completion_wait_seconds(
                        in_flight=self._in_flight,
                        polling_claims=bool(self._ready and self._write_claims),
                    )
                )
            except queue.Empty:
                continue
            self._finish_in_flight(completion.key)
            if completion.error is not None:
                self._stop = True
                self._failure_stopped = True
                if escaped is None and not stops_build(completion.error):
                    raise self._scheduler_failure(
                        step=f"running {_node_label(completion.key)}",
                        error=cast(Exception, completion.error),
                        key=completion.key,
                    ) from completion.error
                if escaped is None:
                    escaped = completion.error
                continue
            if completion.result is not None:
                with self._scheduler_step(step=f"recording {_node_label(completion.key)}'s result"):
                    self._handle_completion(key=completion.key, result=completion.result)
        return escaped

    def _dispatch_ready(self, pool: ThreadPoolExecutor) -> None:
        while self._ready and len(self._in_flight) < self._max_concurrency:
            if self._stop:
                break
            next_key: CompiledObjectKey | None = self._take_ready_key()
            if next_key is None:
                break
            key: CompiledObjectKey = next_key
            if key.resource_type == CompiledResourceType.SOURCE:
                if self._verdicts.holds(key):
                    self._record_skipped(key)
                    self._mark_complete(key)
                    continue
                if not self._pre_dispatch(key):
                    self._mark_complete(key)
                    continue
                self._start_in_flight(key)
                pool.submit(copy_context().run, self._worker, key)
                continue
            if self._verdicts.holds(key):
                self._record_skipped(key)
                self._mark_complete(key)
                continue
            if self._is_concurrent_microbatch(key) and any(
                not self._is_concurrent_microbatch(candidate) and self._has_job_room(candidate)
                for candidate in self._ready
            ):
                self._ready.append(key)
                continue
            if not self._pre_dispatch(key):
                self._mark_complete(key)
                continue
            if self._is_concurrent_microbatch(key):
                with self._microbatch_coordinator_lock:
                    if (
                        len(self._microbatch_coordinators) + self._microbatch_subworkers
                        >= self._max_concurrency
                    ):
                        self._ready.appendleft(key)
                        break
                    self._microbatch_coordinators.add(key)
                self._start_in_flight(key)
                pool.submit(
                    copy_context().run,
                    self._concurrent_microbatch_worker,
                    key=key,
                    pool=pool,
                )
                continue
            self._start_in_flight(key)
            pool.submit(copy_context().run, self._worker, key)

    @contextmanager
    def _scheduler_step(self, *, step: str, key: CompiledObjectKey | None = None) -> Iterator[None]:
        """Stop the build with a `BuildSchedulerError` naming `step` if its own work raises."""

        try:
            yield
        except Exception as error:
            if stops_build(error):
                raise
            self._stop = True
            self._failure_stopped = True
            raise self._scheduler_failure(step=step, error=error, key=key) from error

    def _record_in_flight(self, failure: BuildSchedulerError) -> None:
        """Record the result of each node still running, so none is left without one."""

        while self._in_flight:
            completion: NodeCompletion = self._completion_queue.get()
            self._finish_in_flight(completion.key)
            if completion.error is not None and not stops_build(completion.error):
                escaped: BuildSchedulerError = self._scheduler_failure(
                    step=f"running {_node_label(completion.key)}",
                    error=cast(Exception, completion.error),
                    key=completion.key,
                )
                failure.add_note("\n".join([str(escaped), *getattr(escaped, "__notes__", ())]))
            if completion.result is None:
                continue
            try:
                self._handle_completion(key=completion.key, result=completion.result)
            except Exception as error:  # noqa: BLE001 - the scheduler's first error escapes
                failure.add_note(
                    f"Recording {_node_label(completion.key)}'s result also failed: {error}"
                )

    def _update_microbatch_coordinator_demand(self) -> None:
        """Count the running coordinators and the queued ones whose jobs would let them start."""

        with self._microbatch_coordinator_lock:
            queued_coordinators: int = sum(
                1
                for key in tuple(self._ready)
                if self._is_concurrent_microbatch(key) and self._has_job_room(key)
            )
            self._microbatch_coordinator_demand = min(
                self._max_concurrency,
                len(self._microbatch_coordinators) + queued_coordinators,
            )

    def _init_job_limits(self, runtime: BuildRuntimeParams) -> None:
        """Job limits, each node's jobs, and the lock coordinator threads take to count them."""

        self._job_limits, self._node_jobs = with_python_jobs(
            python_nodes=self._python_nodes,
            job_limits=runtime.job_limits,
            node_jobs=runtime.node_jobs,
        )
        self._job_running: dict[str, int] = {}
        self._job_lock: threading.Lock = threading.Lock()

    def _init_start_limits(
        self, *, runtime: BuildRuntimeParams, python_nodes: ScheduledPythonNodes | None
    ) -> None:
        """What a ready node waits for: job limits, gating audits and, in a worker build, claims."""

        self._python_nodes: ScheduledPythonNodes | None = python_nodes
        self._audit_gates = audit_gates(
            plan=self._plan, end_audits=self._indexes.end_audits, run_audits=runtime.run_audits
        )
        self._gate_audit_results: list[AuditExecutionResult] = []
        self._init_job_limits(runtime)
        self._write_claims: WriteClaims | None = runtime.write_claims
        self._end_audit_reads: frozenset[CompiledObjectKey] = frozenset(
            chain.from_iterable(
                audit.scope_deps
                for audit in (self._indexes.end_audits if runtime.run_audits else ())
            )
        )

    def _take_ready_key(self) -> CompiledObjectKey | None:
        """Remove and return the first ready node with its claim granted and room in its jobs."""

        waiting: frozenset[str] = self._claim_waits()
        if not self._job_limits and not waiting:
            return self._ready.popleft()
        index: int
        key: CompiledObjectKey
        with self._job_lock:
            for index, key in enumerate(self._ready):
                if self._verdicts.holds(key) or (
                    _claim_key(key) not in waiting
                    and self._jobs_have_room(self._node_jobs.get(key, ()))
                ):
                    del self._ready[index]
                    return key
        return None

    def _has_job_room(self, key: CompiledObjectKey) -> bool:
        """Whether `key` has its claim and room in its jobs; a node to skip never waits."""

        if self._verdicts.holds(key):
            return True
        if _claim_key(key) in self._claim_waits():
            return False
        with self._job_lock:
            return self._jobs_have_room(self._node_jobs.get(key, ()))

    def _claim_waits(self) -> frozenset[str]:
        """The nodes other runs held at this worker's latest heartbeat; none outside a worker."""

        if self._write_claims is None:
            return frozenset()
        return frozenset(self._write_claims.waiting())

    def _wait_for_claims(self) -> None:
        """Wait for another run to hand over a claim when every ready node waits for one."""

        if self._write_claims is None:
            raise ExecutorInputError("ready nodes cannot start without write claims")
        self._write_claims.wait()

    def _release_claims(self, keys: Iterable[CompiledObjectKey]) -> None:
        """Give up `keys` and the nodes they read once each and its in-run readers have ended."""

        if self._write_claims is None:
            return
        candidates: set[CompiledObjectKey] = set()
        key: CompiledObjectKey
        for key in keys:
            candidates.add(key)
            candidates.update(self._plan.upstream_deps.get(key, ()))
        ended: list[str] = [
            _claim_key(node)
            for node in candidates
            if node not in self._audit_gates.audits and self._releasable(node)
        ]
        if ended:
            self._write_claims.release(ended)

    def _releasable(self, node: CompiledObjectKey) -> bool:
        """Whether `node` and its in-run readers have ended and no end audit still reads it."""

        readers: tuple[CompiledObjectKey, ...] = self._plan.downstream_deps.get(node, ())
        return (
            self._ended(node)
            and (node not in self._end_audit_reads or self._never_built(node))
            and all(
                self._ended(reader) or reader not in self._selected_execution_keys
                for reader in readers
            )
        )

    def _ended(self, key: CompiledObjectKey) -> bool:
        """Whether `key` has finished in this run, or never will because a failure blocked it."""

        return key in self._completed_keys or (
            self._verdicts.holds(key) and key not in self._in_flight
        )

    def _never_built(self, key: CompiledObjectKey) -> bool:
        """Whether `key` ends with no relation in the target, so no end-of-build audit reads it."""

        return key in self._unbuilt_keys or (
            self._verdicts.holds(key)
            and not (
                key.resource_type == CompiledResourceType.MODEL
                and key.name in self._plan.existing_model_names
            )
        )

    def _jobs_have_room(self, jobs: tuple[str, ...]) -> bool:
        """Whether each of `jobs` runs fewer nodes than its limit; the caller holds `_job_lock`."""

        return all(self._job_running.get(job, 0) < self._job_limits[job] for job in jobs)

    def _add_job_running(self, *, jobs: tuple[str, ...], change: int) -> None:
        """Count `change` more running nodes in each of `jobs`; the caller holds `_job_lock`."""

        job: str
        for job in jobs:
            self._job_running[job] = self._job_running.get(job, 0) + change

    def _start_in_flight(self, key: CompiledObjectKey) -> None:
        self._in_flight.add(key)
        with self._job_lock:
            self._add_job_running(jobs=self._node_jobs.get(key, ()), change=1)

    def _finish_in_flight(self, key: CompiledObjectKey) -> None:
        if key not in self._in_flight:
            return
        self._in_flight.discard(key)
        with self._job_lock:
            self._add_job_running(jobs=self._node_jobs.get(key, ()), change=-1)

    def _report_scheduler_state(self) -> None:
        callback: Callable[[SchedulerState], None] | None = self._callbacks.on_scheduler_state
        if callback is None:
            return
        unresolved_count: int = len(self._selected_execution_keys.difference(self._completed_keys))
        stopped: bool = self._stop and not self._in_flight
        state: SchedulerState = SchedulerState(
            running=len(self._in_flight),
            ready=0 if stopped else len(self._ready),
            waiting=(
                0 if stopped else max(0, unresolved_count - len(self._in_flight) - len(self._ready))
            ),
            limit=self._max_concurrency,
            aborted=unresolved_count if stopped else 0,
        )
        if state == self._last_scheduler_state:
            return
        self._last_scheduler_state = state
        callback(state)

    def _worker(self, key: CompiledObjectKey) -> None:
        run_worker_with_completion(
            key=key,
            connection_pool=self._connection_pool,
            completion_queue=self._completion_queue,
            execute=lambda connection: self._execute_node(key=key, connection=connection),
            build_success=_build_worker_success_completion,
            build_failure=NodeCompletion,
        )

    def _is_concurrent_microbatch(self, key: CompiledObjectKey) -> bool:
        if key.resource_type != CompiledResourceType.MODEL:
            return False
        entry: ModelPlanEntry | None = self._indexes.model_entries_by_key.get(key)
        return bool(
            self._runtime.microbatch_concurrency
            and entry is not None
            and entry.incremental_mode == IncrementalMode.MICROBATCH
            and entry.incremental_strategy == IncrementalStrategy.DELETE_INSERT
            and entry.batch_concurrency > 1
            and entry.action != PlanAction.CREATE_TABLE
        )

    def _concurrent_microbatch_worker(
        self, *, key: CompiledObjectKey, pool: ThreadPoolExecutor
    ) -> None:
        run_worker_with_completion(
            key=key,
            connection_pool=self._connection_pool,
            completion_queue=self._completion_queue,
            execute=lambda connection: self._execute_concurrent_microbatch_node(
                key=key, pool=pool, connection=connection
            ),
            build_success=_build_worker_success_completion,
            build_failure=NodeCompletion,
        )

    def _execute_concurrent_microbatch_node(
        self, *, key: CompiledObjectKey, pool: ThreadPoolExecutor, connection: Any
    ) -> ModelExecutionResult:
        try:
            with (
                output_node_scope(f"{key.resource_type}:{key.name}"),
                user_query_tag_scope(text=self._runtime.node_query_tags.get(key)),
                CostContext.scope(
                    run_id=self._run_id,
                    resource_type=str(key.resource_type),
                    resource_name=key.name,
                    ledger_path=(
                        self._runtime_dir / "executions" / self._run_id / "statements.jsonl"
                    ),
                    on_statement_complete=self._on_statement_complete,
                ),
            ):
                return self._at_node_boundary(
                    key=key,
                    connection=connection,
                    work=lambda: self._run_concurrent_microbatch_model(
                        key=key, pool=pool, connection=connection
                    ),
                )
        finally:
            with self._microbatch_coordinator_lock:
                self._microbatch_coordinators.discard(key)

    def _run_concurrent_microbatch_model(
        self, *, key: CompiledObjectKey, pool: ThreadPoolExecutor, connection: Any
    ) -> ModelExecutionResult:
        failure: str | None = self._switch_failure(key=key, connection=connection)
        if failure is not None:
            return failed_result(
                ModelExecutionResult,
                code=BUILD_WORKER_FAILED_CODE,
                model_name=key.name,
                reason=failure,
            )
        return self._execute_model_node(
            key=key,
            connection=connection,
            microbatch_batch_runner=lambda batches, concurrency, execute: (
                self._run_microbatch_subwork(
                    pool=pool,
                    jobs=self._node_jobs.get(key, ()),
                    warehouse=self._node_warehouses.get(key),
                    coordinator_connection=connection,
                    batches=batches,
                    concurrency=concurrency,
                    execute=execute,
                )
            ),
        )

    def _run_microbatch_subwork(
        self,
        *,
        pool: ThreadPoolExecutor,
        jobs: tuple[str, ...],
        warehouse: str | None = None,
        coordinator_connection: Any,
        batches: tuple[BatchWindow, ...],
        concurrency: int,
        execute: MicrobatchBatchExecutor,
    ) -> tuple[MicrobatchPhaseOutcome, ...]:
        if not batches:
            return ()
        model_subworker_limit: int = max(0, concurrency - 1)
        if model_subworker_limit == 0:
            return tuple(execute(batch, coordinator_connection) for batch in batches)
        results: dict[int, MicrobatchPhaseOutcome] = {}
        pending_batches: deque[BatchWindow] = deque(batches)
        in_flight: dict[Future[MicrobatchPhaseOutcome], BatchWindow] = {}

        def submit_one() -> tuple[Future[MicrobatchPhaseOutcome], BatchWindow]:
            batch: BatchWindow = pending_batches.popleft()
            try:
                future: Future[MicrobatchPhaseOutcome] = cast(
                    Future[MicrobatchPhaseOutcome],
                    pool.submit(
                        copy_context().run,
                        self._run_microbatch_batch_worker,
                        jobs=jobs,
                        warehouse=warehouse,
                        batch=batch,
                        execute=execute,
                    ),
                )
            except BaseException:
                self._release_microbatch_subworker(jobs)
                raise
            return future, batch

        submitted_future: Future[MicrobatchPhaseOutcome]
        submitted_batch: BatchWindow
        while (
            len(pending_batches) > 1
            and len(in_flight) < model_subworker_limit
            and self._reserve_microbatch_subworker(jobs)
        ):
            submitted_future, submitted_batch = submit_one()
            in_flight[submitted_future] = submitted_batch
        coordinator_batch: BatchWindow = pending_batches.popleft()
        try:
            coordinator_result: MicrobatchPhaseOutcome = execute(
                coordinator_batch, coordinator_connection
            )
        except BaseException:
            self._cancel_microbatch_subworkers(futures=tuple(in_flight), jobs=jobs)
            _ = wait(tuple(in_flight))
            raise
        results[coordinator_batch.index] = coordinator_result
        failed: bool = coordinator_result.failure is not None
        if failed:
            self._cancel_microbatch_subworkers(futures=tuple(in_flight), jobs=jobs)
        first_exception: BaseException | None = None
        while in_flight:
            completed, _ = wait(tuple(in_flight), return_when=FIRST_COMPLETED)
            for future in completed:
                batch: BatchWindow = in_flight.pop(future)
                try:
                    outcome: MicrobatchPhaseOutcome = future.result()
                except CancelledError:
                    continue
                except BaseException as exc:
                    if first_exception is None:
                        first_exception = exc
                    failed = True
                    self._cancel_microbatch_subworkers(futures=tuple(in_flight), jobs=jobs)
                    continue
                results[batch.index] = outcome
                if outcome.failure is not None:
                    failed = True
                    self._cancel_microbatch_subworkers(futures=tuple(in_flight), jobs=jobs)
            while (
                not failed
                and pending_batches
                and len(in_flight) < model_subworker_limit
                and self._reserve_microbatch_subworker(jobs)
            ):
                submitted_future, submitted_batch = submit_one()
                in_flight[submitted_future] = submitted_batch
        if first_exception is not None:
            raise first_exception
        while not failed and pending_batches:
            batch = pending_batches.popleft()
            outcome: MicrobatchPhaseOutcome = execute(batch, coordinator_connection)
            results[batch.index] = outcome
            failed = outcome.failure is not None
        return tuple(results[index] for index in sorted(results))

    def _run_microbatch_batch_worker(
        self,
        *,
        jobs: tuple[str, ...],
        warehouse: str | None = None,
        batch: BatchWindow,
        execute: MicrobatchBatchExecutor,
    ) -> MicrobatchPhaseOutcome:
        connection: Any = self._connection_pool.get()
        try:
            if self._session_warehouses is not None:
                self._session_warehouses.use(connection=connection, warehouse=warehouse)
            outcome: MicrobatchPhaseOutcome = execute(batch, connection)
        except Exception:
            self._connection_recovery.check_before_reuse(connection)
            raise
        else:
            if outcome.failure is not None:
                self._connection_recovery.check_before_reuse(connection)
            return outcome
        finally:
            try:
                self._connection_pool.put(connection)
            finally:
                self._release_microbatch_subworker(jobs)

    def _reserve_microbatch_subworker(self, jobs: tuple[str, ...]) -> bool:
        """Take a sub-worker slot, and one in each of its coordinator's jobs, if all are free."""

        with self._microbatch_coordinator_lock:
            if (
                max(
                    len(self._microbatch_coordinators),
                    self._microbatch_coordinator_demand,
                )
                + self._microbatch_subworkers
                >= self._max_concurrency
            ):
                return False
            with self._job_lock:
                if not self._jobs_have_room(jobs):
                    return False
                self._add_job_running(jobs=jobs, change=1)
            self._microbatch_subworkers += 1
            return True

    def _release_microbatch_subworker(self, jobs: tuple[str, ...]) -> None:
        with self._microbatch_coordinator_lock:
            self._microbatch_subworkers -= 1
            with self._job_lock:
                self._add_job_running(jobs=jobs, change=-1)

    def _cancel_microbatch_subworkers(
        self, *, futures: tuple[Future[MicrobatchPhaseOutcome], ...], jobs: tuple[str, ...]
    ) -> None:
        for future in futures:
            if not future.cancelled() and future.cancel():
                self._release_microbatch_subworker(jobs)

    def _pre_dispatch(self, key: CompiledObjectKey) -> bool:
        """Run pre-dispatch checks. Returns False if the node should be skipped."""

        enforce_execution_deadline()
        if key.resource_type == CompiledResourceType.SQL_TEST:
            if not self._run_tests:
                return False
            return True

        if key.resource_type == CompiledResourceType.SOURCE:
            return key in self._indexes.source_load_entries_by_key

        if key.resource_type == CompiledResourceType.LOAD:
            return key in self._indexes.load_entries_by_key

        if key.resource_type == CompiledResourceType.MODEL:
            if not self._run_audits:
                return True
            model_entry: ModelPlanEntry | None = self._indexes.model_entries_by_key.get(key)
            if model_entry is None:
                return False
            if self._run_source_audits(source_keys=self._plan.upstream_deps.get(key, ())):
                self._record_skipped_result(
                    key=key,
                    result=ModelExecutionResult(
                        model_name=model_entry.name,
                        status=ExecutionStatus.SKIPPED,
                        skip_reason=self._node_skip_reason(key),
                        skipped_because_of=self._node_skip_root(key),
                    ),
                )
                if self._fail_fast:
                    self._stop = True
                    self._failure_stopped = True
                return False

        return True

    def _mark_unbuilt(self, *, key: CompiledObjectKey) -> None:
        """Record that `key` was not built, unless it is a model whose relation already exists."""

        if (
            key.resource_type == CompiledResourceType.MODEL
            and key.name in self._plan.existing_model_names
        ):
            return
        self._unbuilt_keys.add(key)

    def _can_run_end_audit(self, *, audit: AuditPlanEntry) -> bool:
        """Whether every read of an end-of-build audit exists: built this run or in the target."""

        return audit.name not in self._plan.audits_not_run and self._unbuilt_keys.isdisjoint(
            audit.scope_deps
        )

    def _skip_reason(self, *, audit: AuditPlanEntry) -> str:
        """Why an end-of-build audit doesn't run: a read the target lacks, or one not built."""

        missing: tuple[str, ...] = self._plan.audits_not_run.get(audit.name, ())
        if missing:
            verb: str = "which doesn't" if len(missing) == 1 else "which don't"
            return f"reads {', '.join(missing)}, {verb} exist in the target"
        unbuilt: CompiledObjectKey = next(
            key for key in audit.scope_deps if key in self._unbuilt_keys
        )
        return f"reads {unbuilt.name}, which was not built"

    def _unloaded_selected_sources(self) -> tuple[CompiledObjectKey, ...]:
        """Sources audited at the end: all of them with loading off, else only explicit ones."""

        return tuple(
            key
            for key in self._plan.execution_order
            if key in self._plan.end_audit_source_keys
            and key not in self._indexes.source_load_entries_by_key
        )

    def _run_source_audits(self, *, source_keys: tuple[CompiledObjectKey, ...]) -> bool:
        """Run the audits of sources that have not run them yet; whether one blocks its readers."""

        audit_run: SourceAuditRunResult = run_pending_source_audits(
            source_keys=source_keys,
            plan=self._plan,
            source_audits_by_source=self._indexes.source_audits_by_source,
            executed_source_audits=frozenset(self._executed_source_audits),
            failed_sources=frozenset(self._failed_sources),
            adapter=self._adapter,
            connection=self._scheduler_connection.for_use(),
            fail_fast=self._fail_fast,
            run_id=self._run_id,
        )
        self._executed_source_audits.update(audit_run.executed_source_names)
        self._failed_sources.update(audit_run.failed_source_names)
        failed: frozenset[str] = frozenset(audit_run.failed_source_names)
        source_key: CompiledObjectKey
        for source_key in source_keys:
            if (
                source_key.resource_type == CompiledResourceType.SOURCE
                and source_key.name in failed
            ):
                self._release_claims(self._verdicts.record(source_key, NodeOutcome.FAILED))
        self._source_audit_results.extend(audit_run.audit_results)
        return audit_run.blocked

    def _execute_node(self, *, key: CompiledObjectKey, connection: Any) -> ScheduledResult:
        gate: AuditPlanEntry | None = self._audit_gates.audits.get(key)
        if gate is not None:
            return run_end_audits(
                end_audits=(gate,),
                adapter=self._adapter,
                connection=connection,
                model_locations=self._plan.model_locations,
                seed_locations=self._plan.seed_locations,
                source_map=self._plan.source_map,
                run_id=self._run_id,
            )[0]
        if key.resource_type == CompiledResourceType.PYTHON:
            return cast(ScheduledPythonNodes, self._python_nodes).run_scheduled(
                name=key.name, connection=connection, session_warehouses=self._session_warehouses
            )
        resource_kind: str = self._canonical_resource_kind(key=key)
        planned: ModelPlanEntry | None = self._indexes.model_entries_by_key.get(key)
        with ResourceAttemptLifecycle(
            resource_id=canonical_resource_id(indexes=self._indexes, key=key),
            resource_kind=resource_kind,
            resource_name=key.name,
            run_id=self._run_id,
            plan_action=None if planned is None else str(planned.action),
            plan_reason_code=None if planned is None else str(planned.reason),
        ) as lifecycle:
            with (
                output_node_scope(f"{key.resource_type}:{key.name}"),
                user_query_tag_scope(text=self._runtime.node_query_tags.get(key)),
                CostContext.scope(
                    run_id=self._run_id,
                    resource_type=str(key.resource_type),
                    resource_name=key.name,
                    ledger_path=(
                        self._runtime_dir / "executions" / self._run_id / "statements.jsonl"
                    ),
                    on_statement_complete=self._on_statement_complete,
                ),
            ):
                result: BuildNodeResult = self._at_node_boundary(
                    key=key,
                    connection=connection,
                    work=lambda: self._execute_node_with_cost_context(
                        key=key, connection=connection
                    ),
                )
                if key.resource_type == CompiledResourceType.LOAD:
                    load_result: LoadExecutionResult = cast(LoadExecutionResult, result)
                    result = own_failure_or_recorded(
                        result=load_result,
                        recorded=self._at_node_boundary(
                            key=key,
                            connection=connection,
                            work=lambda: record_build_load_result(
                                result=load_result,
                                adapter=self._adapter,
                                connection_config=self._connection_config,
                                connection=connection,
                                runtime=self._runtime,
                            ),
                        ),
                    )
            if _resource_result_failed(result):
                lifecycle.failed(error_code=None if result.failure is None else result.failure.code)
            elif getattr(result, "status", None) == ExecutionStatus.SKIPPED:
                record_skip(
                    lifecycle=lifecycle,
                    key=key,
                    result=result,
                    cause=self._skip_cause(key),
                )
            return result

    def _canonical_resource_kind(self, *, key: CompiledObjectKey) -> str:
        if key.resource_type == CompiledResourceType.MODEL:
            entry: ModelPlanEntry | None = self._indexes.model_entries_by_key.get(key)
            if entry is not None:
                return _model_execution_resource_kind(entry.materialization_type).value
        if key.resource_type == CompiledResourceType.SQL_TEST:
            return "test"
        if key.resource_type == CompiledResourceType.SOURCE:
            source: SourceEntry | None = self._plan.source_map.get(key.name)
            if source is not None:
                return load_resource_kind(source).value
        return str(key.resource_type)

    def _execute_node_with_cost_context(
        self, *, key: CompiledObjectKey, connection: Any
    ) -> BuildNodeResult:
        """Execute a single node. Runs in a worker thread (or scheduler thread for serial)."""

        failure: BuildNodeResult | None = self._enter_node_warehouse(key=key, connection=connection)
        if failure is not None:
            return failure
        if key.resource_type == CompiledResourceType.SEED:
            return self._execute_seed_node(key=key, connection=connection)
        if key.resource_type == CompiledResourceType.SOURCE:
            return self._execute_source_node(key=key, connection=connection)
        if key.resource_type == CompiledResourceType.LOAD:
            return execute_build_load_node(
                entry=self._indexes.load_entries_by_key[key],
                plan=self._plan,
                adapter=self._adapter,
                connection_config=self._connection_config,
                connection=connection,
                runtime=self._runtime,
                callbacks=self._callbacks,
            )
        if key.resource_type in {CompiledResourceType.UDF, CompiledResourceType.TABLE_FN}:
            return self._execute_function_node(key=key, connection=connection)
        if key.resource_type == CompiledResourceType.SQL_TEST:
            return self._execute_test_node(key=key, connection=connection)
        if key.resource_type == CompiledResourceType.MODEL:
            return self._execute_model_node(key=key, connection=connection)
        return failed_result(
            ModelExecutionResult,
            reason=f"unknown executable resource type '{key.resource_type}'",
            code=BUILD_UNKNOWN_RESOURCE_FAILED_CODE,
            model_name=key.name,
        )

    def _build_warehouse(self, connection: Any) -> str | None:
        """The target's build warehouse, whichever job's or `--warehouse` `connection` is on now."""

        overridden, configured = self._configured_warehouse
        if overridden:
            return configured if isinstance(configured, str) else None
        if self._session_warehouses is None:
            return self._adapter.session_warehouse(connection=connection)
        return self._session_warehouses.build_warehouse(connection=connection)

    def _switch_failure(self, *, key: CompiledObjectKey, connection: Any) -> str | None:
        """Put `connection` on the node's job warehouse, or the build's; why it could not."""

        if self._session_warehouses is None:
            return None
        warehouse: str | None = self._node_warehouses.get(key)
        try:
            self._session_warehouses.use(connection=connection, warehouse=warehouse)
        except Exception as error:  # noqa: BLE001 - the node fails with the reason
            return (
                f"cannot run on warehouse {warehouse}: {error}"
                if warehouse is not None
                else f"cannot return to the build's warehouse: {error}"
            )
        return None

    def _enter_node_warehouse(
        self, *, key: CompiledObjectKey, connection: Any
    ) -> BuildNodeResult | None:
        """Put `connection` on the node's warehouse; the node's own kind of failure if not."""

        failure: str | None = self._switch_failure(key=key, connection=connection)
        if failure is None:
            return None
        return failed_node_result(
            key=key, plan=self._plan, reason=failure, code=BUILD_WORKER_FAILED_CODE
        )

    def _at_node_boundary[ResultT](
        self, *, key: CompiledObjectKey, connection: Any, work: Callable[[], ResultT]
    ) -> ResultT:
        """`work`'s result at the node boundary; a node failure probes its connection."""

        try:
            result: ResultT = work()
        except Exception as error:
            return cast(
                ResultT, self._node_error_result(key=key, connection=connection, error=error)
            )
        if _resource_result_failed(result):
            self._connection_recovery.check_before_reuse(connection)
        return result

    def _node_error_result(
        self, *, key: CompiledObjectKey, connection: Any, error: Exception
    ) -> BuildNodeResult:
        """Node `key`'s failure for `error`, which escapes instead when it stops the build."""

        if stops_build(error):
            raise error
        self._connection_recovery.check_before_reuse(connection)
        return failed_node_result(
            key=key,
            plan=self._plan,
            reason=node_error_reason(error),
            error=error,
            code=node_error_code(error),
            phase=ExecutionPhase.EXECUTE,
            rows=self._progress.rows(key),
        )

    def _scheduler_failure(
        self, *, step: str, error: Exception, key: CompiledObjectKey | None = None
    ) -> BuildSchedulerError:
        """Stop the build at `step`, first failing node `key` when it has no result yet."""

        reason: str = SCHEDULER_FAILURE_REASON.format(step=step)
        failure: BuildSchedulerError = BuildSchedulerError(
            f"{reason}: {type(error).__name__}: {error}"
        )
        if key is not None and key not in self._completed_keys:
            try:
                self._handle_completion(
                    key=key,
                    result=failed_node_result(
                        key=key,
                        plan=self._plan,
                        reason=reason,
                        error=error,
                        code=node_error_code(error),
                    ),
                )
            except Exception as recording_error:  # noqa: BLE001 - the scheduler's error escapes
                failure.add_note(f"Recording the node's failure also failed: {recording_error}")
        return failure

    def _execute_source_node(
        self, *, key: CompiledObjectKey, connection: Any
    ) -> LoadExecutionResult:
        skipped: LoadExecutionResult | None = verdict_load_skip(
            source=self._plan.source_map[key.name], key=key, verdicts=self._verdicts
        )
        if skipped is not None:
            return skipped
        return execute_build_source_node(
            key=key,
            plan=self._plan,
            loader_functions_by_name=self._loader_functions_by_name,
            loader_ref_entries=self._loader_ref_entries,
            adapter=self._adapter,
            connection_config=with_session_warehouse(
                connection_config=self._connection_config,
                warehouse=self._node_warehouses.get(key),
            ),
            connection=connection,
            runtime=self._runtime,
            callbacks=self._callbacks,
            schema_prepared=self._schema_prepared,
        )

    def _execute_seed_node(self, *, key: CompiledObjectKey, connection: Any) -> SeedExecutionResult:
        seed_entry: SeedPlanEntry | None = self._indexes.seed_entries_by_key.get(key)
        if seed_entry is None:
            return failed_result(
                SeedExecutionResult,
                reason="seed entry not found",
                code=SEED_ENTRY_MISSING_CODE,
                seed_name=key.name,
            )
        if self._on_progress is not None:
            self._on_progress(f"seed: {seed_entry.name}")
        if self._on_node_start is not None:
            self._on_node_start(seed_entry.name, resource_kind=ExecutionResourceKind.SEED)
        start: float = time.monotonic()
        log_debug_event(
            logger=_DEBUG_LOGGER,
            message="",
            sqlbuild_subject="seed",
            sqlbuild_name=seed_entry.name,
            sqlbuild_event="start",
            sqlbuild_kind="seed",
        )
        with diagnostics_context(
            sqlbuild_subject="seed",
            sqlbuild_name=seed_entry.name,
            sqlbuild_phase="load",
            sqlbuild_kind="seed",
        ):
            if self._before_node_write is not None:
                self._before_node_write(entry=seed_entry, connection=connection)
            result: SeedExecutionResult = execute_seed(
                seed_entry=seed_entry,
                adapter=self._adapter,
                connection=connection,
                statement_recorder=StatementRecorder(),
                run_id=self._run_id,
                query_change_tracking=self._query_change_tracking,
                schema_prepared=self._schema_prepared,
                fingerprint_writes=self.fingerprint_writes,
            )
        if result.status == ExecutionStatus.SUCCESS:
            result = self._with_seed_audits(key=key, result=result, connection=connection)
        duration: int = int((time.monotonic() - start) * 1000)
        completed_result: SeedExecutionResult = dataclasses.replace(result, duration_ms=duration)
        log_debug_event(
            logger=_DEBUG_LOGGER,
            message="",
            sqlbuild_subject="seed",
            sqlbuild_name=seed_entry.name,
            sqlbuild_event="complete",
            sqlbuild_status=completed_result.status.lower(),
            sqlbuild_duration_ms=duration,
        )
        return completed_result

    def _execute_test_node(
        self, *, key: CompiledObjectKey, connection: Any
    ) -> SqlTestExecutionResult:
        return execute_build_test_node(
            test_entry=self._indexes.test_entries_by_key.get(key),
            key=key,
            adapter=self._adapter,
            connection=connection,
            on_progress=self._on_progress,
            timeouts=self._runtime.test_timeouts,
        )

    def _execute_function_node(
        self, *, key: CompiledObjectKey, connection: Any
    ) -> FunctionExecutionResult:
        return execute_build_function_node(
            function_entry=self._indexes.function_entries_by_key.get(key),
            key=key,
            adapter=self._adapter,
            connection=connection,
            on_progress=self._on_progress,
            on_node_start=self._on_node_start,
            run_id=self._run_id,
            query_change_tracking=self._query_change_tracking,
            schema_prepared=self._schema_prepared,
        )

    def _execute_model_node(
        self,
        *,
        key: CompiledObjectKey,
        connection: Any,
        microbatch_batch_runner: Callable[
            [
                tuple[BatchWindow, ...],
                int,
                Callable[[BatchWindow, Any], MicrobatchPhaseOutcome],
            ],
            tuple[MicrobatchPhaseOutcome, ...],
        ]
        | None = None,
    ) -> ModelExecutionResult:
        model_entry: ModelPlanEntry | None = self._indexes.model_entries_by_key.get(key)
        if model_entry is None:
            return failed_result(
                ModelExecutionResult,
                reason="model entry not found",
                code=BUILD_MODEL_ENTRY_MISSING_CODE,
                model_name=key.name,
            )
        if self._on_progress is not None:
            self._on_progress(f"model: {model_entry.name}")
        if self._on_node_start is not None:
            self._on_node_start(
                model_entry.name,
                resource_kind=_model_execution_resource_kind(model_entry.materialization_type),
            )

        model_audits: tuple[AuditPlanEntry, ...] = (
            self._indexes.model_audits_by_model.get(model_entry.name, ())
            if self._run_audits
            else ()
        )
        microbatch_event_store: MicrobatchEventStore | None = None
        microbatch_event_store_resolver: Callable[[Any], MicrobatchEventStore] | None = None
        microbatch_scope: MicrobatchScope | None = None
        start: float = time.monotonic()
        log_debug_event(
            logger=_DEBUG_LOGGER,
            message="",
            sqlbuild_subject="model",
            sqlbuild_name=model_entry.name,
            sqlbuild_event="start",
            sqlbuild_kind=model_entry.materialization_type,
        )
        with (
            diagnostics_context(
                sqlbuild_subject="model",
                sqlbuild_name=model_entry.name,
                sqlbuild_kind=model_entry.materialization_type,
            ),
            item_deadline_scope(
                kind=ItemKind.MODEL,
                name=model_entry.name,
                policy=model_timeout_policy(model_entry),
                adapter=self._adapter,
                connection=connection,
            ) as deadline,
        ):
            try:
                if self._before_node_write is not None:
                    self._before_node_write(entry=model_entry, connection=connection)
                table_type_entry: TableTypePlanEntry | None = self._table_type_entries.get(
                    model_entry.name
                )
                if table_type_entry is not None and not materialization_recreates_relation(
                    model_entry
                ):
                    apply_table_type_conversion(
                        entry=table_type_entry, adapter=self._adapter, connection=connection
                    )
                if (
                    model_entry.incremental_mode == IncrementalMode.MICROBATCH
                    and model_entry.batch_concurrency > 1
                ):
                    microbatch_event_store, microbatch_scope = self._resolve_microbatch_state(
                        model_entry=model_entry, connection=connection
                    )
                    microbatch_event_store_resolver = partial(
                        lambda connection, *, entry: self._microbatch_store_for_connection(
                            connection=connection, model_entry=entry
                        ),
                        entry=model_entry,
                    )
                bound_views: BoundViewGuard = bound_old_name_view_guard(
                    plan=self._plan,
                    adapter=self._adapter,
                    connection=connection,
                    destination=model_entry.destination,
                )
                result: ModelExecutionResult = self._dispatch_keeping_old_names(
                    model_entry=model_entry,
                    connection=connection,
                    dispatch=lambda: _dispatch_model(
                        context=ModelMaterializationContext(
                            entry=model_entry,
                            adapter=self._adapter,
                            connection=connection,
                            model_locations=self._plan.model_locations,
                            seed_locations=self._plan.seed_locations,
                            source_map=self._plan.source_map,
                            python_source_read_map=self._plan.python_source_entries,
                            model_audits=model_audits,
                            run_id=self._run_id,
                            query_change_tracking=self._query_change_tracking,
                            schema_prepared=self._schema_prepared,
                            hook_functions=self._plan.hook_functions,
                            enforce_explicit_references=self._plan.enforce_explicit_references,
                            effective_target_name=self._target,
                            target_config=self._runtime.target_config,
                            effective_vars=self._effective_vars,
                            providers=self._providers,
                            python_identity_recorder=self._python_identity_recorder,
                            microbatch_event_store=microbatch_event_store,
                            microbatch_event_store_resolver=microbatch_event_store_resolver,
                            microbatch_scope=microbatch_scope,
                            microbatch_model_version_hash=model_entry.fingerprint_version_hash,
                            microbatch_unaccounted_partition_policy=(
                                model_entry.unaccounted_partition_policy
                                or self._runtime.microbatch_unaccounted_partition_policy
                            ),
                            microbatch_lease_check=self._runtime.microbatch_lease_check,
                            microbatch_global_concurrency=self._max_concurrency,
                            microbatch_batch_runner=microbatch_batch_runner,
                            on_batch_complete=self._on_batch_complete,
                            watermark_resolver=self._watermark_resolver,
                            bound_views=bound_views,
                            fingerprint_writes=self.fingerprint_writes,
                            dynamic_hold=self._runtime.dynamic_hold,
                            build_warehouse=self._build_warehouse,
                        ),
                        promotion_mode=self._promotion_mode,
                        snapshots=self._snapshots,
                        allow_snapshot_schema_change=self._allow_snapshot_schema_change,
                        custom_materializations=self._custom_materializations,
                        target=self._target,
                        effective_vars=self._effective_vars,
                        warehouse_relations=self._warehouse_relations,
                        on_progress=self._on_sub_progress,
                    ),
                )
                if result.status == ExecutionStatus.SUCCESS:
                    if microbatch_event_store is not None and microbatch_scope is not None:
                        result = dataclasses.replace(
                            result,
                            microbatch_physical_generation_id=(
                                microbatch_scope.physical_generation_id
                            ),
                        )
            except Exception as error:
                result = cast(
                    ModelExecutionResult,
                    self._node_error_result(key=key, connection=connection, error=error),
                )
        timed_out: bool = deadline is not None and deadline.expired
        if result.status == ExecutionStatus.FAILED and not timed_out:
            result = self._named_unbuilt_functions(key=key, connection=connection, result=result)
        if deadline is not None and deadline.expired and result.status == ExecutionStatus.FAILED:
            result = timed_out_model_result(result=result, report=deadline.report())
        duration: int = int((time.monotonic() - start) * 1000)
        completed_result: ModelExecutionResult = dataclasses.replace(result, duration_ms=duration)
        log_debug_event(
            logger=_DEBUG_LOGGER,
            message="",
            sqlbuild_subject="model",
            sqlbuild_name=model_entry.name,
            sqlbuild_event="complete",
            sqlbuild_status=completed_result.status.lower(),
            sqlbuild_duration_ms=duration,
        )
        return completed_result

    def _named_unbuilt_functions(
        self, *, key: CompiledObjectKey, connection: Any, result: ModelExecutionResult
    ) -> ModelExecutionResult:
        """`result`, or why: the excluded functions the model calls that the warehouse lacks."""

        try:
            reason: str | None = unbuilt_functions_reason(
                plan=self._plan, key=key, adapter=self._adapter, connection=connection
            )
        except Exception:
            return result
        if reason is None:
            return result
        return failed_result(result, reason=reason, code=BUILD_FUNCTION_EXCLUDED_CODE)

    def _dispatch_keeping_old_names(
        self,
        *,
        model_entry: ModelPlanEntry,
        connection: Any,
        dispatch: Callable[[], ModelExecutionResult],
    ) -> ModelExecutionResult:
        """Materialize, reconcile retention, then keep old names working after the build."""

        result: ModelExecutionResult = dispatch()
        if result.status != ExecutionStatus.SUCCESS:
            return result
        reconcile_model_retention(
            plan=self._plan,
            adapter=self._adapter,
            connection=connection,
            model_name=model_entry.name,
        )
        try:
            warnings: tuple[str, ...] = complete_old_name_views(
                plan=self._plan,
                adapter=self._adapter,
                connection=connection,
                model_name=model_entry.name,
                destination=model_entry.destination,
                run_id=self._run_id,
            )
        except ExecutorInputError as error:
            return failed_result(result, error=error, code=error.code, error_help=error.help)
        if not warnings:
            return result
        return dataclasses.replace(result, warning_messages=(*result.warning_messages, *warnings))

    def _resolve_microbatch_state(
        self, *, model_entry: ModelPlanEntry, connection: Any
    ) -> tuple[MicrobatchEventStore, MicrobatchScope]:
        resolver: (
            Callable[[ModelPlanEntry, object], tuple[MicrobatchEventStore, MicrobatchScope]] | None
        ) = self._runtime.microbatch_state_resolver
        if resolver is not None:
            return resolver(model_entry, connection)
        return (
            DirectMicrobatchEventStore(adapter=self._adapter, connection=connection),
            direct_microbatch_scope(
                adapter=self._adapter, connection=connection, entry=model_entry
            ),
        )

    def _microbatch_store_for_connection(
        self, *, connection: Any, model_entry: ModelPlanEntry
    ) -> MicrobatchEventStore:
        resolver: (
            Callable[[ModelPlanEntry, object], tuple[MicrobatchEventStore, MicrobatchScope]] | None
        ) = self._runtime.microbatch_state_resolver
        if resolver is not None:
            return resolver(model_entry, connection)[0]
        return DirectMicrobatchEventStore(adapter=self._adapter, connection=connection)

    def _handle_completion(
        self,
        *,
        key: CompiledObjectKey,
        result: ScheduledResult,
    ) -> None:
        """Process a completed node: record its result and outcome, and enqueue what is ready."""

        if isinstance(result, PythonNodeExecutionResult):
            cast(ScheduledPythonNodes, self._python_nodes).complete_scheduled(result)
            self._mark_complete(key)
            return
        if isinstance(result, AuditExecutionResult):
            self._record_gate_audit(key=key, result=result)
            return
        outcome: NodeOutcome = NodeOutcome.SUCCEEDED
        if isinstance(result, SeedExecutionResult):
            self._source_audit_results.extend(self._seed_audit_results.pop(key, ()))
            self._seed_results.append(result)
            if result.status == ExecutionStatus.FAILED:
                outcome = NodeOutcome.FAILED
        elif isinstance(result, SqlTestExecutionResult):
            self._test_results.append(result)
            if result.outcome != SqlTestOutcome.PASS:
                outcome = NodeOutcome.FAILED
        elif isinstance(result, FunctionExecutionResult):
            self._function_results.append(result)
            if result.status == ExecutionStatus.FAILED:
                outcome = NodeOutcome.FAILED
        elif isinstance(result, LoadExecutionResult):
            self._load_results.append(result)
            if result.status == ExecutionStatus.FAILED:
                outcome = NodeOutcome.FAILED
            elif result.status == ExecutionStatus.SKIPPED:
                outcome = (
                    NodeOutcome.NOT_RUN if result.skip_mode == SkipMode.HARD else NodeOutcome.KEPT
                )
        elif isinstance(result, ModelExecutionResult):
            self._model_results.append(result)
            publish_completed_audit_results(result.audit_results)
            if result.status == ExecutionStatus.FAILED:
                outcome = NodeOutcome.FAILED
            elif result.status == ExecutionStatus.SKIPPED:
                outcome = NodeOutcome.NOT_RUN
        newly_held: tuple[CompiledObjectKey, ...] = self._verdicts.record(key, outcome)
        if outcome == NodeOutcome.KEPT and key in self._verdicts.unbuilt():
            outcome = NodeOutcome.NOT_RUN
        if outcome in {NodeOutcome.FAILED, NodeOutcome.NOT_RUN}:
            self._mark_unbuilt(key=key)
            if self._fail_fast:
                self._stop = True
                self._failure_stopped |= outcome == NodeOutcome.FAILED or self._failed_root(key)
        if self._on_node_complete is not None:
            self._on_node_complete(result)
        self._mark_complete(key)
        if newly_held:
            self._release_claims(newly_held)

    def _record_gate_audit(self, *, key: CompiledObjectKey, result: AuditExecutionResult) -> None:
        """Record a gating audit's result; one that blocks holds back the models it gates."""

        self._gate_audit_results.append(result)
        if result.blocks and self._fail_fast:
            self._stop = True
            self._failure_stopped = True
        newly_held: tuple[CompiledObjectKey, ...] = self._verdicts.record(
            key, NodeOutcome.FAILED if result.blocks else NodeOutcome.SUCCEEDED
        )
        self._mark_complete(key)
        if newly_held:
            self._release_claims(newly_held)

    def _with_seed_audits(
        self, *, key: CompiledObjectKey, result: SeedExecutionResult, connection: Any
    ) -> SeedExecutionResult:
        """Run a loaded seed's audits within its attempt; an error-severity failure fails it."""

        if not self._run_audits:
            return result
        audits: tuple[AuditPlanEntry, ...] = self._indexes.seed_audits_by_seed.get(key.name, ())
        if not audits:
            return result
        results: tuple[AuditExecutionResult, ...] = run_end_audits(
            end_audits=audits,
            adapter=self._adapter,
            connection=connection,
            model_locations=self._plan.model_locations,
            seed_locations=self._plan.seed_locations,
            source_map=self._plan.source_map,
            run_id=self._run_id,
            quality_scope="seed",
        )
        self._seed_audit_results[key] = results
        if not any(audit.blocks for audit in results):
            return result
        return failed_result(
            result,
            reason=audit_failure_message(audit_results=results, consequence="seed already loaded"),
            code=RUN_AUDIT_FAILED_CODE,
            phase="audit",
        )

    def _mark_complete(self, key: CompiledObjectKey) -> None:
        """Mark a key complete and enqueue any downstream that become ready."""

        self._completed_keys.add(key)
        self._release_claims((key,))
        downstream: tuple[CompiledObjectKey, ...] = (
            *self._plan.downstream_deps.get(key, ()),
            *self._audit_gates.downstream.get(key, ()),
        )
        neighbor: CompiledObjectKey
        for neighbor in downstream:
            if neighbor not in self._selected_execution_keys:
                continue
            if neighbor in self._completed_keys:
                continue
            self._in_degree[neighbor] = self._in_degree.get(neighbor, 1) - 1
            if self._in_degree[neighbor] <= 0:
                self._ready.append(neighbor)

    def _node_skip_reason(self, key: CompiledObjectKey) -> str:
        """Why `key` is skipped: what blocked it, or the stopped build."""

        stopped: str = "--fail-fast stopped the build" if self._fail_fast else "the build stopped"
        skip: tuple[str, str, str] | None = self._verdicts.skip(key)
        return stopped if skip is None else skip[0]

    def _node_skip_root(self, key: CompiledObjectKey) -> str | None:
        """The node whose outcome held `key` back, by graph id; none when the build stopped."""

        skip: tuple[str, str, str] | None = self._verdicts.skip(key)
        return None if skip is None else skip[2]

    def _stop_at_start(self) -> None:
        """Stop a fail-fast build that starts with nodes held back, noting whether a failure did."""

        held: frozenset[CompiledObjectKey] = self._verdicts.held()
        if self._fail_fast and (self._unbuilt_keys or held):
            self._stop = True
            self._failure_stopped = any(map(self._failed_root, self._unbuilt_keys | held))

    def _skip_cause(self, key: CompiledObjectKey) -> SkipOrigin | None:
        return self._verdicts.skip_cause(canonical_resource_id(indexes=self._indexes, key=key))

    def _failed_root(self, key: CompiledObjectKey) -> bool:
        """Whether `key` did not run because a node failed."""

        return (cause := self._skip_cause(key)) is not None and cause.failed

    def _record_skipped(self, key: CompiledObjectKey) -> None:
        gate: AuditPlanEntry | None = self._audit_gates.audits.get(key)
        if gate is not None:
            self._gate_audit_results.append(
                skipped_end_audit(
                    audit=gate,
                    not_run=False,
                    skip_reason=self._node_skip_reason(key),
                    run_id=self._run_id,
                )
            )
            _ = self._verdicts.record(key, NodeOutcome.NOT_RUN)
            return
        if key.resource_type == CompiledResourceType.PYTHON:
            cast(ScheduledPythonNodes, self._python_nodes).skip_scheduled(
                name=key.name,
                stopped=self._node_skip_reason(key),
                build_stopped=self._failure_stopped,
                connection=self._scheduler_connection.for_use(),
            )
            return
        result: (
            ModelExecutionResult
            | SeedExecutionResult
            | FunctionExecutionResult
            | LoadExecutionResult
            | None
        ) = skipped_node_result(
            key=key,
            indexes=self._indexes,
            source_map=self._plan.source_map,
            reason=self._node_skip_reason(key),
        )
        if result is not None:
            root: str | None = self._node_skip_root(key)
            stopped: bool = root is None and self._failure_stopped
            self._record_skipped_result(
                key=key,
                result=dataclasses.replace(result, skipped_because_of=root, build_stopped=stopped),
            )

    def _record_skipped_result(
        self,
        *,
        key: CompiledObjectKey,
        result: ModelExecutionResult
        | SeedExecutionResult
        | FunctionExecutionResult
        | LoadExecutionResult,
    ) -> None:
        with ResourceAttemptLifecycle(
            resource_id=canonical_resource_id(indexes=self._indexes, key=key),
            resource_kind=self._canonical_resource_kind(key=key),
            resource_name=key.name,
            run_id=self._run_id,
        ) as lifecycle:
            skip_mode: object = getattr(result, "skip_mode", None)
            self._mark_unbuilt(key=key)
            lifecycle.skipped(
                skip_code="stopped" if result.build_stopped else "scheduler",
                skip_mode=getattr(skip_mode, "value", None),
                cause=self._skip_cause(key),
            )
        if isinstance(result, ModelExecutionResult):
            self._model_results.append(result)
            publish_completed_audit_results(result.audit_results)
        elif isinstance(result, SeedExecutionResult):
            self._seed_results.append(result)
        elif isinstance(result, FunctionExecutionResult):
            self._function_results.append(result)
        else:
            self._load_results.append(result)
        newly_held: tuple[CompiledObjectKey, ...] = self._verdicts.record(
            key, NodeOutcome.KEPT if skip_mode == SkipMode.SOFT else NodeOutcome.NOT_RUN
        )
        if self._on_node_complete is not None:
            self._on_node_complete(result)
        if newly_held:
            self._release_claims(newly_held)

    def _skip_remaining(self) -> None:
        """Skip all nodes that were never dispatched."""

        key: CompiledObjectKey
        for key in (*self._plan.execution_order, *self._audit_gates.audits):
            if key in self._completed_keys:
                continue
            if key in self._in_flight:
                continue
            self._record_skipped(key)
