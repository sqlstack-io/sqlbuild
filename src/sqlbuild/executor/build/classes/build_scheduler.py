"""Concurrent build scheduler using ready-queue DAG dispatch."""

from __future__ import annotations

import dataclasses
import logging
import queue
import sys
import time
from collections.abc import Callable, Iterable, Mapping, Set
from functools import partial
from itertools import chain
from pathlib import Path
from typing import Any, cast

from dagnet.diagnostics.main.diagnostics_context import diagnostics_context
from dagnet.engine.classes.dag_engine import DagEngine
from dagnet.engine.main.stops_build import stops_build
from dagnet.engine.models import EngineGraph, EngineLimits, NodeCompletion
from dagnet.provider.classes.container import ProviderContainer
from dagnet.runtime.execution_limits.classes.connection_recovery import ConnectionRecovery
from dagnet.runtime.execution_limits.exceptions import ExecutionDurationLimitError
from dagnet.runtime.execution_limits.main.enforce_execution_deadline import (
    enforce_execution_deadline,
)
from dagnet.runtime.execution_limits.main.item_deadline_scope import item_deadline_scope
from dagnet.runtime.execution_limits.types import ItemKind

from sqlbuild._native import (
    AuditPlanEntry,
    BuildVerdicts,
    CompiledObjectKey,
    CompiledResourceType,
    CostContext,
    DiscoveredLoaderFunction,
    FailureRecord,
    FunctionPlanEntry,
    IncrementalMode,
    IncrementalStrategy,
    ModelPlanEntry,
    NodeOutcome,
    PlanAction,
    PlanOutput,
    SeedPlanEntry,
    SinkPlanEntry,
    SkipOrigin,
    SnapshotsConfig,
    SourceEntry,
    SqlTestPlanEntry,
    TableTypePlanEntry,
    interrupt_observed,
    output_node_scope,
    termination_requested,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationInfo
from sqlbuild.adapter.contract.types import TablePromotionMode
from sqlbuild.compiler.python_nodes.types import SkipMode
from sqlbuild.cost.models import StatementExecutionTelemetry
from sqlbuild.diagnostics.main.log_debug_event import log_debug_event
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.auditing.main.publish_completed_audit_results import (
    publish_completed_audit_results,
)
from sqlbuild.executor.auditing.models import AuditExecutionResult
from sqlbuild.executor.build._helpers.end_audits import run_end_audits
from sqlbuild.executor.build._helpers.indexes import build_execution_indexes, canonical_resource_id
from sqlbuild.executor.build._helpers.load_node import (
    colliding_sinks,
    execute_build_load_node,
    execute_build_sink_node,
    own_failure_or_recorded,
    record_build_load_result,
    sink_delivers,
    table_reporter,
    verdict_load_skip,
)
from sqlbuild.executor.build._helpers.model_timeouts import (
    model_timeout_policy,
    timed_out_model_result,
)
from sqlbuild.executor.build._helpers.node_errors import (
    failed_node_result,
    node_error_reason,
)
from sqlbuild.executor.build._helpers.retention import (
    apply_table_type_conversion,
    materialization_recreates_relation,
    reconcile_model_retention,
)
from sqlbuild.executor.build._helpers.scheduler import (
    _dispatch_model,
    _model_execution_resource_kind,
    canonical_resource_kind,
    completion_wait_seconds,
    execute_build_function_node,
    execute_build_test_node,
    settle_python_steps,
    with_python_jobs,
)
from sqlbuild.executor.build._helpers.skipped_node import (
    record_skip,
    record_unrun,
    skipped_node_result,
)
from sqlbuild.executor.build._helpers.source_audits import run_pending_source_audits
from sqlbuild.executor.build._helpers.source_node import execute_build_source_node
from sqlbuild.executor.build.classes.end_audits import EndAudits
from sqlbuild.executor.build.classes.node_progress import NodeProgress
from sqlbuild.executor.build.classes.pass_through import PassThrough
from sqlbuild.executor.build.classes.scheduler_connection import SchedulerConnection
from sqlbuild.executor.build.constants import (
    APPEND_RETRY_PHASES,
    BUILD_FUNCTION_EXCLUDED_CODE,
    BUILD_MODEL_ENTRY_MISSING_CODE,
    BUILD_UNKNOWN_RESOURCE_FAILED_CODE,
    BUILD_WORKER_FAILED_CODE,
    RETRY_WAIT_SLICE_SECONDS,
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
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.loads.constants import SINK_COLLISIONS_UNCHECKED
from sqlbuild.executor.migrations.main._bound_old_name_view_guard import (
    bound_old_name_view_guard,
)
from sqlbuild.executor.migrations.main._complete_old_name_views import complete_old_name_views
from sqlbuild.executor.python_nodes.main._abandoned_steps_running import abandoned_steps_running
from sqlbuild.executor.python_nodes.models import PythonNodeExecutionResult
from sqlbuild.executor.python_nodes.types import PythonIdentityRecorder
from sqlbuild.executor.run.classes.fingerprint_writes import FingerprintWrites
from sqlbuild.executor.run.classes.runtime_watermark_resolver import RuntimeWatermarkResolver
from sqlbuild.executor.run.models import (
    BatchWindow,
    BoundViewGuard,
    MicrobatchBatchProgress,
    MicrobatchPhaseOutcome,
    ModelExecutionResult,
    ModelMaterializationContext,
)
from sqlbuild.executor.run.types import ExecutionPhase
from sqlbuild.executor.scheduling.classes.recovering_connection_pool import RecoveringConnectionPool
from sqlbuild.executor.scheduling.classes.session_warehouses import (
    SessionWarehouses,
    configured_warehouse,
    split_configured_warehouse,
    with_session_warehouse,
)
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.main._node_error_code import node_error_code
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
from sqlbuild.runtime.contracts.types import ExecutionResourceKind, NodeStartCallback
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)
from sqlbuild.runtime.query_tags.main.user_query_tag_scope import user_query_tag_scope

_DEBUG_LOGGER: logging.Logger = logging.getLogger("sqlbuild.execution")
_GATE_KIND: str = "end_audit_gate"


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


def _claim_key(key: CompiledObjectKey) -> str:
    """The `kind:name` key a write claim names `key` by."""

    return f"{key.resource_type}:{key.name}"


def _resource_result_failed(result: object) -> bool:
    if isinstance(result, SqlTestExecutionResult):
        return result.outcome != SqlTestOutcome.PASS
    return getattr(result, "status", None) == ExecutionStatus.FAILED


class BuildScheduler:
    """DAG-aware scheduler that dispatches nodes as their dependencies complete."""

    _end_audits: EndAudits = EndAudits()
    """The build's end-of-build audits, those that gate models among its nodes; none by default."""

    _pass_through: PassThrough = PassThrough()
    """Left-out nodes between the build's nodes, which end once what they wait on has."""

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
        self._watermark_resolver: RuntimeWatermarkResolver = RuntimeWatermarkResolver()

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

        self._connection_recovery: ConnectionRecovery = self._recovery(connection_config)
        self._selected_execution_keys: frozenset[CompiledObjectKey] = frozenset(
            (*plan.execution_order, *self._end_audits.gates)
        )
        job_limits, node_jobs = with_python_jobs(
            python_nodes=self._python_nodes,
            job_limits=runtime.job_limits,
            node_jobs=runtime.node_jobs,
        )
        self._engine: DagEngine[CompiledObjectKey, ScheduledResult] = DagEngine(
            host=self,
            runners=(
                {
                    **dict.fromkeys(map(str, CompiledResourceType), self._run_warehouse_node),
                    str(CompiledResourceType.PYTHON): self._run_python_node,
                    _GATE_KIND: self._run_end_audit,
                },
                self._node_kind,
            ),
            slots=RecoveringConnectionPool(recovery=self._connection_recovery),
            recovery=self._connection_recovery,
            graph=EngineGraph(
                selected=self._selected_execution_keys,
                successors=lambda key: self._end_audits.after(key=key, deps=plan.downstream_deps),
            ),
            limits=EngineLimits(
                max_concurrency=len(connections), job_limits=job_limits, node_jobs=node_jobs
            ),
            claims=(runtime.write_claims, _claim_key),
            failure=BuildSchedulerError,
            abandonable=self._python_nodes is not None,
            on_state=self._callbacks.on_scheduler_state,
        )
        self._engine.coordinate(
            coordinating=self._is_concurrent_microbatch,
            runner=self._run_microbatch_coordinator,
        )
        self._engine.completed.update(self._verdicts.ended())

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
        self._refuse_colliding_sinks()
        self._compute_in_degrees()
        self._release_settled_claims()
        self._seed_ready_queue()

        try:
            if self._engine.max_concurrency == 1 and self._python_nodes is None:
                self._engine.run_serial()
            else:
                self._engine.run_concurrent()
        finally:
            if not abandoned_steps_running():
                if self._session_warehouses is not None:
                    self._session_warehouses.restore()
                self._close_replacement_connections()

        enforce_execution_deadline()
        self._skip_remaining()
        if self._run_audits and not self._engine.stop:
            _ = self._run_source_audits(source_keys=self._unloaded_selected_sources())

        return (
            tuple(self._model_results),
            tuple(self._seed_results),
            (*self._function_results, *self._registration_failures.values()),
            tuple(self._load_results),
            tuple(sorted(self._test_results, key=self._test_result_order)),
            tuple(self._source_audit_results),
            self._end_audits.finish(
                connection=self._scheduler_connection.for_use, unbuilt=self._unbuilt_keys
            ),
        )

    def _refuse_colliding_sinks(self) -> None:
        """Refuse each sink whose connection resolves its table to another sink's."""

        if self._engine.stop:
            return
        try:
            refused: dict[CompiledObjectKey, SinkPlanEntry] = colliding_sinks(
                entries=self._indexes.sink_entries_by_key,
                warehouse=(
                    self._adapter,
                    self._connection_config,
                    self._scheduler_connection.for_use(),
                ),
                runtime=self._runtime,
            )
        except Exception as error:  # noqa: BLE001 - the check never stops a build that ran before it
            _ = sys.stderr.write(SINK_COLLISIONS_UNCHECKED.format(error=error))
            return
        self._indexes.sink_entries_by_key.update(refused)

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
            self._engine.slots.put(self._with_connection_functions(connection))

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
        self._pass_through = PassThrough(
            selected=self._selected_execution_keys,
            ended=self._engine.completed,
            deps=(self._plan.upstream_deps, self._plan.downstream_deps),
            end_audits=self._end_audits,
        )
        self._engine.start(waits=self._pass_through.waits(), pass_through=self._pass_through.nodes)

    def _seed_ready_queue(self) -> None:
        self._engine.seed((*self._plan.execution_order, *self._end_audits.gates))

    def _release_settled_claims(self) -> None:
        """Before the build, give up what preparation settled: ingress loads and what they block."""

        self.release_claims(self._engine.completed | self._verdicts.held())

    def _init_start_limits(
        self, *, runtime: BuildRuntimeParams, python_nodes: ScheduledPythonNodes | None
    ) -> None:
        """What a ready node waits for: job limits, gating audits and, in a worker build, claims."""

        self._python_nodes: ScheduledPythonNodes | None = python_nodes
        self._end_audits = EndAudits(
            plan=self._plan,
            adapter=self._adapter,
            run_id=self._run_id,
            audits=self._indexes.end_audits if runtime.run_audits else (),
        )
        self._end_audit_reads: frozenset[CompiledObjectKey] = frozenset(
            chain.from_iterable(
                audit.scope_deps
                for audit in (self._indexes.end_audits if runtime.run_audits else ())
            )
        )

    def release_claims(self, keys: Iterable[CompiledObjectKey]) -> None:
        """Give up `keys` and the nodes they read once each and its in-run readers have ended."""

        if self._engine.write_claims is None:
            return
        given: tuple[CompiledObjectKey, ...] = tuple(keys)
        candidates: set[CompiledObjectKey] = self._pass_through.ended(
            key for key in given if self._ended(key)
        )
        key: CompiledObjectKey
        for key in given:
            candidates.add(key)
            candidates.update(self._plan.upstream_deps.get(key, ()))
        ended: list[str] = [_claim_key(node) for node in candidates if self._releasable(node)]
        if ended:
            self._engine.write_claims.release(ended)

    def _releasable(self, node: CompiledObjectKey) -> bool:
        """Whether `node` and its in-run readers have ended and no end audit still reads it."""

        readers: tuple[CompiledObjectKey, ...] = self._plan.downstream_deps.get(node, ())
        return (
            node not in self._end_audits.gates
            and self._ended(node)
            and (node not in self._end_audit_reads or self._never_built(node))
            and all(
                not self._pass_through.open(reader)
                and (self._ended(reader) or reader not in self._selected_execution_keys)
                for reader in readers
            )
        )

    def _ended(self, key: CompiledObjectKey) -> bool:
        """Whether `key` has finished in this run, or never will because a failure blocked it."""

        return key in self._engine.completed or (
            self._verdicts.holds(key) and key not in self._engine.in_flight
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

    def _execute_concurrent_microbatch_node(
        self, *, key: CompiledObjectKey, connection: Any
    ) -> ModelExecutionResult:
        with (
            output_node_scope(f"{key.resource_type}:{key.name}"),
            user_query_tag_scope(text=self._runtime.node_query_tags.get(key)),
            CostContext.scope(
                run_id=self._run_id,
                resource_type=str(key.resource_type),
                resource_name=key.name,
                ledger_path=(self._runtime_dir / "executions" / self._run_id / "statements.jsonl"),
                on_statement_complete=self._on_statement_complete,
            ),
        ):
            return self._at_node_boundary(
                key=key,
                connection=connection,
                work=lambda: self._run_concurrent_microbatch_model(key=key, connection=connection),
            )

    def _run_concurrent_microbatch_model(
        self, *, key: CompiledObjectKey, connection: Any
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
            microbatch_batch_runner=lambda batches, concurrency, execute: self._engine.run_subwork(
                key=key,
                slot=connection,
                items=batches,
                concurrency=concurrency,
                execute=execute,
                prepare=self._batch_warehouse(key),
            ),
        )

    def _batch_warehouse(self, key: CompiledObjectKey) -> Callable[[Any], None] | None:
        """Put a batch's connection on its model's warehouse, when the build switches any."""

        session_warehouses: SessionWarehouses | None = self._session_warehouses
        if session_warehouses is None:
            return None
        warehouse: str | None = self._node_warehouses.get(key)
        return lambda connection: session_warehouses.use(connection=connection, warehouse=warehouse)

    def pre_dispatch(self, key: CompiledObjectKey) -> bool:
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

        if key.resource_type == CompiledResourceType.SINK:
            if sink_delivers(key=key, indexes=self._indexes, models=self._model_results):
                return True
            self.record_skipped(key)
            return False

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
                    self._engine.stop = True
                    self._engine.failure_stopped = True
                return False

        return True

    def holds(self, key: CompiledObjectKey) -> bool:
        """Whether an earlier outcome holds `key` back, so it is skipped without running."""

        return self._verdicts.holds(key)

    def termination_requested(self) -> bool:
        """Whether the CLI received a termination signal."""

        return termination_requested()

    def settle_after_cancel(
        self,
        *,
        completions: queue.Queue[NodeCompletion[CompiledObjectKey, ScheduledResult]],
        in_flight: Set[CompiledObjectKey],
        finish: Callable[[CompiledObjectKey], None],
    ) -> bool:
        """After an interrupt, let Python steps end in their grace; whether any still runs."""

        if self._python_nodes is None:
            return False
        return settle_python_steps(
            python_nodes=self._python_nodes,
            completions=completions,
            in_flight=in_flight,
            finish=finish,
        )

    def completion_wait(
        self, *, in_flight: Set[CompiledObjectKey], polling_claims: bool
    ) -> float | None:
        """Wait until the next claim poll and, while a Python step runs, the build deadline."""

        return completion_wait_seconds(in_flight=in_flight, polling_claims=polling_claims)

    def _mark_unbuilt(self, *, key: CompiledObjectKey) -> None:
        """Record that `key` was not built, unless it is a model whose relation already exists."""

        if (
            key.resource_type == CompiledResourceType.MODEL
            and key.name in self._plan.existing_model_names
        ):
            return
        self._unbuilt_keys.add(key)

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
                self.release_claims(self._verdicts.record(source_key, NodeOutcome.FAILED))
        self._source_audit_results.extend(audit_run.audit_results)
        return audit_run.blocked

    def _node_kind(self, key: CompiledObjectKey) -> str:
        """The runner kind of `key`: a gating audit, or its resource type."""

        return _GATE_KIND if key in self._end_audits.gates else str(key.resource_type)

    def _run_end_audit(self, *, key: CompiledObjectKey, slot: Any) -> AuditExecutionResult:
        failure: str | None = self._switch_failure(key=key, connection=slot)
        return self._end_audits.run(key=key, connection=slot, warehouse_failure=failure)

    def _run_python_node(self, *, key: CompiledObjectKey, slot: Any) -> PythonNodeExecutionResult:
        return cast(ScheduledPythonNodes, self._python_nodes).run_scheduled(
            name=key.name, connection=slot, session_warehouses=self._session_warehouses
        )

    def _run_warehouse_node(self, *, key: CompiledObjectKey, slot: Any) -> ScheduledResult:
        return self._execute_node(key=key, connection=slot)

    def _run_microbatch_coordinator(
        self, *, key: CompiledObjectKey, slot: Any
    ) -> ModelExecutionResult:
        return self._execute_concurrent_microbatch_node(key=key, connection=slot)

    def _execute_node(self, *, key: CompiledObjectKey, connection: Any) -> ScheduledResult:
        """Run warehouse node `key`, rerunning a failed attempt as its job's `[retry]` allows."""

        attempts, delay_seconds = self._retry_policy(key)
        attempt: int = 1
        while True:
            result: ScheduledResult = self._execute_attempt(
                key=key, connection=connection, attempt=attempt
            )
            if attempt >= attempts or not self._retryable(key=key, result=result):
                return result
            self._report_retry(
                key=key, result=result, attempt=attempt, of=(attempts, delay_seconds)
            )
            if not self._wait_before_retry(delay_seconds):
                return result
            connection = self._usable_for_retry(connection)
            attempt += 1

    def _retry_policy(self, key: CompiledObjectKey) -> tuple[int, int]:
        """`key`'s `(attempts, delay_seconds)`; one for a server worker, a load or a microbatch."""

        planned: ModelPlanEntry | None = self._indexes.model_entries_by_key.get(key)
        if (
            self._runtime.write_claims is not None
            or key.resource_type == CompiledResourceType.LOAD
            or (planned is not None and planned.incremental_mode == IncrementalMode.MICROBATCH)
        ):
            return (1, 0)
        return self._runtime.node_retries.get(key, (1, 0))

    def _retryable(self, *, key: CompiledObjectKey, result: ScheduledResult) -> bool:
        """Whether failed `result` of `key` can rerun its plan without applying a write twice."""

        planned: ModelPlanEntry | None = self._indexes.model_entries_by_key.get(key)
        return (
            _resource_result_failed(result)
            and getattr(result, "promoted_relation", None) is None
            and (
                planned is None
                or planned.action != PlanAction.INCREMENTAL_APPEND
                or getattr(result, "failed_phase", None) in APPEND_RETRY_PHASES
            )
            and not self._stopping()
        )

    def _stopping(self) -> bool:
        """Whether the build stops: fail-fast, SIGTERM or a Ctrl+C the command has seen."""

        return self._engine.stop or termination_requested() or interrupt_observed()

    def _wait_before_retry(self, delay_seconds: int) -> bool:
        """Wait `delay_seconds` for a retry; False once the build stops or passes its deadline."""

        until: float = time.monotonic() + delay_seconds
        while not self._stopping():
            try:
                enforce_execution_deadline()
            except ExecutionDurationLimitError:
                return False
            remaining: float = until - time.monotonic()
            if remaining <= 0:
                return True
            time.sleep(min(remaining, RETRY_WAIT_SLICE_SECONDS))
        return False

    def _usable_for_retry(self, connection: Any) -> Any:
        """`connection` or its replacement, the original marked so the pool replaces it too."""

        usable: Any = self._connection_recovery.usable(connection)
        if usable is not connection:
            self._connection_recovery.check_before_reuse(connection)
        return usable

    def _report_retry(
        self, *, key: CompiledObjectKey, result: ScheduledResult, attempt: int, of: tuple[int, int]
    ) -> None:
        """Say that attempt `attempt` of `key`'s `(attempts, delay_seconds)` failed, and why."""

        if self._callbacks.on_lifecycle_progress is None:
            return
        failure: FailureRecord | None = getattr(result, "failure", None)
        code: str = "" if failure is None or failure.code is None else f"[{failure.code}] "
        reason: str = "" if failure is None else f": {code}{failure.reason}"
        self._callbacks.on_lifecycle_progress(
            f"    Retry {key.name}  attempt {attempt} of {of[0]} failed, "
            f"retrying in {of[1]}s{reason}"
        )

    def _execute_attempt(
        self, *, key: CompiledObjectKey, connection: Any, attempt: int
    ) -> ScheduledResult:
        """Run warehouse node `key` as attempt `attempt`, with its scopes and node boundary."""

        planned: ModelPlanEntry | None = self._indexes.model_entries_by_key.get(key)
        with ResourceAttemptLifecycle(
            resource_id=canonical_resource_id(indexes=self._indexes, key=key),
            resource_kind=canonical_resource_kind(indexes=self._indexes, plan=self._plan, key=key),
            resource_name=key.name,
            attempt_number=attempt,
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
                if key.resource_type in {CompiledResourceType.LOAD, CompiledResourceType.SINK}:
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
                on_table=table_reporter(
                    load=key.name,
                    source_map=self._plan.source_map,
                    report=self._engine.report_partial,
                ),
            )
        if key.resource_type == CompiledResourceType.SINK:
            return execute_build_sink_node(
                entry=self._indexes.sink_entries_by_key[key],
                warehouse=(self._adapter, self._connection_config, connection),
                build=(self._runtime, self._callbacks),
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

    def scheduler_failure(
        self, *, step: str, error: Exception, key: CompiledObjectKey | None = None
    ) -> BuildSchedulerError:
        """Stop the build at `step`, first failing node `key` when it has no result yet."""

        reason: str = SCHEDULER_FAILURE_REASON.format(step=step)
        failure: BuildSchedulerError = BuildSchedulerError(
            f"{reason}: {type(error).__name__}: {error}"
        )
        if key is not None and key not in self._engine.completed:
            try:
                self.complete(
                    key=key,
                    result=self._end_audits.failed(key=key, error=error)
                    or failed_node_result(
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
                promotion_mode=self._promotion_mode,
                audits=partial(self._run_seed_audits, key=key, connection=connection),
            )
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
                            microbatch_global_concurrency=self._engine.max_concurrency,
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

    def complete(
        self,
        *,
        key: CompiledObjectKey,
        result: ScheduledResult,
    ) -> None:
        """Process a completed node: record its result and outcome, and enqueue what is ready."""

        if isinstance(result, PythonNodeExecutionResult):
            cast(ScheduledPythonNodes, self._python_nodes).complete_scheduled(result)
            self._engine.mark_complete(key)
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
        elif isinstance(result, AuditExecutionResult):
            outcome = self._end_audits.record(result)
        newly_held: tuple[CompiledObjectKey, ...] = self._verdicts.record(key, outcome)
        if outcome == NodeOutcome.KEPT and key in self._verdicts.unbuilt():
            outcome = NodeOutcome.NOT_RUN
        if outcome in {NodeOutcome.FAILED, NodeOutcome.NOT_RUN}:
            self._mark_unbuilt(key=key)
            if self._fail_fast:
                self._engine.stop = True
                self._engine.failure_stopped |= outcome == NodeOutcome.FAILED or self._failed_root(
                    key
                )
        if self._on_node_complete is not None and key not in self._end_audits.gates:
            self._on_node_complete(result)
        self._engine.mark_complete(key)
        if newly_held:
            self.release_claims(newly_held)

    def _run_seed_audits(
        self, *, overrides: dict[str, str] | None, key: CompiledObjectKey, connection: Any
    ) -> tuple[AuditExecutionResult, ...]:
        """Run a seed's audits within its attempt, reading `overrides` in place of their names."""

        if not self._run_audits:
            return ()
        audits: tuple[AuditPlanEntry, ...] = self._indexes.seed_audits_by_seed.get(key.name, ())
        if not audits:
            return ()
        results: tuple[AuditExecutionResult, ...] = run_end_audits(
            end_audits=audits,
            adapter=self._adapter,
            connection=connection,
            model_locations=self._plan.model_locations,
            seed_locations=self._plan.seed_locations,
            source_map=self._plan.source_map,
            run_id=self._run_id,
            quality_scope="seed",
            relation_overrides=overrides,
        )
        self._seed_audit_results[key] = results
        return results

    def finish_partial(self, key: CompiledObjectKey) -> None:
        """End source `key` as loaded, so its readers start and its load's failure can't hold it."""

        if key not in self._selected_execution_keys or key in self._engine.completed:
            return
        _ = self._verdicts.record(key, NodeOutcome.SUCCEEDED)
        self._engine.mark_complete(key)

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
            self._engine.stop = True
            self._engine.failure_stopped = any(map(self._failed_root, self._unbuilt_keys | held))

    def _skip_cause(self, key: CompiledObjectKey) -> SkipOrigin | None:
        return self._verdicts.skip_cause(canonical_resource_id(indexes=self._indexes, key=key))

    def _failed_root(self, key: CompiledObjectKey) -> bool:
        """Whether `key` did not run because a node failed."""

        return (cause := self._skip_cause(key)) is not None and cause.failed

    def record_skipped(self, key: CompiledObjectKey) -> None:
        if key in self._end_audits.gates:
            reason: str = self._node_skip_reason(key)
            _ = self._verdicts.record(key, self._end_audits.skipped(key=key, reason=reason))
            return
        if key.resource_type == CompiledResourceType.PYTHON:
            cast(ScheduledPythonNodes, self._python_nodes).skip_scheduled(
                name=key.name,
                stopped=self._node_skip_reason(key),
                build_stopped=self._engine.failure_stopped,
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
            built=(self._model_results, self._verdicts, self._engine.stop),
        )
        if result is not None:
            refused: bool = _resource_result_failed(result)
            root: str | None = None if refused else self._node_skip_root(key)
            stopped: bool = not refused and root is None and self._engine.failure_stopped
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
            resource_kind=canonical_resource_kind(indexes=self._indexes, plan=self._plan, key=key),
            resource_name=key.name,
            run_id=self._run_id,
        ) as lifecycle:
            skip_mode: object = getattr(result, "skip_mode", None)
            self._mark_unbuilt(key=key)
            record_unrun(lifecycle=lifecycle, result=result, cause=self._skip_cause(key))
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
            self.release_claims(newly_held)

    def _skip_remaining(self) -> None:
        """Skip all nodes that were never dispatched."""

        key: CompiledObjectKey
        for key in (*self._plan.execution_order, *self._end_audits.gates):
            if key in self._engine.completed:
                continue
            if key in self._engine.in_flight:
                continue
            self.record_skipped(key)
