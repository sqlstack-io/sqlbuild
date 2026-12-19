"""Concurrent build scheduler dispatch helpers."""

from __future__ import annotations

import dataclasses
import logging
import queue
import sys
import threading
import time
from collections.abc import Callable, Iterable, Mapping, Set
from concurrent.futures import ThreadPoolExecutor
from itertools import chain, repeat
from typing import Any

from sqlbuild._native import (
    MICROBATCH_END_SENTINEL,
    MICROBATCH_START_SENTINEL,
    CommandTerminated,
    CompiledObjectKey,
    CompiledResourceType,
    FunctionPlanEntry,
    IncrementalMode,
    MaterializationType,
    ModelPlanEntry,
    PlanAction,
    PlanOutput,
    PlanReason,
    SnapshotsConfig,
    SourceEntry,
    SqlTestPlanEntry,
    assert_no_unresolved_sql_markers,
    replaces_incremental_relation,
    resolve_cursor_intrinsics,
    termination_requested,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationInfo
from sqlbuild.adapter.contract.types import TablePromotionMode
from sqlbuild.adapter.relations.main.cached_relation_exists import cached_relation_exists
from sqlbuild.adapter.relations.main.resolve_relation_location_qualified_name import (
    resolve_relation_location_qualified_name,
)
from sqlbuild.compiler.python_nodes.types import PythonNodeStatus
from sqlbuild.diagnostics.main.diagnostics_context import diagnostics_context
from sqlbuild.diagnostics.main.log_debug_event import log_debug_event
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.build.constants import (
    BUILD_CUSTOM_MATERIALIZATION_MISSING_CODE,
    BUILD_FIRST_BUILD_OVER_EXISTING_CODE,
    BUILD_SOURCE_FRESHNESS_BLOCKED_CODE,
    CLAIM_POLL_SECONDS,
    DYNAMIC_ACTIONS,
    INCREMENTAL_ACTIONS,
)
from sqlbuild.executor.build.models import (
    BuildIndexes,
    FunctionExecutionResult,
    NodeCompletion,
)
from sqlbuild.executor.build.types import ScheduledPythonNodes, ScheduledResult
from sqlbuild.executor.custom.models import MaterializationResult
from sqlbuild.executor.functions.constants import FUNCTION_ENTRY_MISSING_CODE
from sqlbuild.executor.functions.main._execute import execute_function
from sqlbuild.executor.load.main._resource_kind import load_resource_kind
from sqlbuild.executor.python_nodes.constants import (
    ABANDONABLE_THREAD_PREFIX,
    ABANDONED_STEPS_NOTICE,
    CANCEL_GRACE_SECONDS,
    CANCEL_REPEAT_SECONDS,
)
from sqlbuild.executor.python_nodes.exceptions import StepCancelled
from sqlbuild.executor.python_nodes.main._callbacks_deadline import callbacks_deadline
from sqlbuild.executor.python_nodes.models import PythonNodeExecutionResult
from sqlbuild.executor.run.main._execute import (
    execute_custom_entry,
    execute_dynamic_entry,
    execute_incremental_entry,
    execute_microbatch_entry,
    execute_snapshot_entry,
    execute_table_entry,
    execute_view_entry,
    with_waiting_on_empty_inputs_warning,
)
from sqlbuild.executor.run.models import ModelExecutionResult, ModelMaterializationContext
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.executor.testing.constants import SQL_TEST_ENTRY_MISSING_CODE
from sqlbuild.executor.testing.main._execute import execute_sql_test
from sqlbuild.executor.testing.models import SqlTestExecutionResult
from sqlbuild.runtime.contracts.types import ExecutionResourceKind, NodeStartCallback
from sqlbuild.runtime.execution_limits.classes.cancel_scope import CancelScope
from sqlbuild.runtime.execution_limits.main.cancel_running_statements import (
    cancel_running_statements,
)
from sqlbuild.runtime.execution_limits.main.current_build_deadline import current_build_deadline
from sqlbuild.runtime.execution_limits.main.running_step import running_step
from sqlbuild.runtime.execution_limits.models import ExecutionDeadline, RunItemTimeouts
from sqlbuild.runtime.observability.classes.statement_lifecycle import StatementLifecycle
from sqlbuild.runtime.observability.constants import MODEL_BUILD_PURPOSE

_DEBUG_LOGGER: logging.Logger = logging.getLogger("sqlbuild.execution")


def _build_worker_success_completion(
    *, key: CompiledObjectKey, result: ScheduledResult
) -> NodeCompletion:
    return NodeCompletion(key=key, result=result)


def _dispatch_model(
    *,
    context: ModelMaterializationContext,
    promotion_mode: TablePromotionMode,
    snapshots: SnapshotsConfig,
    allow_snapshot_schema_change: bool,
    custom_materializations: Mapping[str, Callable[..., MaterializationResult]] | None = None,
    target: str = "",
    effective_vars: dict[str, object] | None = None,
    warehouse_relations: dict[str, RelationInfo] | None = None,
    on_progress: Callable[[str], None] | None = None,
) -> ModelExecutionResult:
    """Route a model to the correct executor, then report a stalled cursor window as a warning."""

    with StatementLifecycle.purpose_scope(MODEL_BUILD_PURPOSE):
        return with_waiting_on_empty_inputs_warning(
            _dispatch_model_entry(
                context=context,
                promotion_mode=promotion_mode,
                snapshots=snapshots,
                allow_snapshot_schema_change=allow_snapshot_schema_change,
                custom_materializations=custom_materializations,
                target=target,
                effective_vars=effective_vars,
                warehouse_relations=warehouse_relations,
                on_progress=on_progress,
            )
        )


def _dispatch_model_entry(
    *,
    context: ModelMaterializationContext,
    promotion_mode: TablePromotionMode,
    snapshots: SnapshotsConfig,
    allow_snapshot_schema_change: bool,
    custom_materializations: Mapping[str, Callable[..., MaterializationResult]] | None = None,
    target: str = "",
    effective_vars: dict[str, object] | None = None,
    warehouse_relations: dict[str, RelationInfo] | None = None,
    on_progress: Callable[[str], None] | None = None,
) -> ModelExecutionResult:
    """Route a model to the correct executor based on action and mode."""

    entry: ModelPlanEntry = context.entry
    if entry.action == PlanAction.SKIP:
        return ModelExecutionResult(
            model_name=entry.name,
            status=ExecutionStatus.SKIPPED,
            skip_reason=_plan_skip_reason(entry),
            error_code=_plan_skip_error_code(entry),
        )

    _assert_model_sql_ready_for_execution(entry)

    if entry.action == PlanAction.CUSTOM:
        mat_name: str | None = entry.custom_materialization_name
        registry: Mapping[str, Callable[..., MaterializationResult]] = custom_materializations or {}
        if mat_name is None or mat_name not in registry:
            return failed_result(
                ModelExecutionResult,
                reason=f"custom materialization '{mat_name}' not found in registry",
                code=BUILD_CUSTOM_MATERIALIZATION_MISSING_CODE,
                model_name=entry.name,
            )
        existing: RelationInfo | None = (warehouse_relations or {}).get(entry.name)
        return execute_custom_entry(
            context=context,
            declared_columns=entry.declared_columns,
            materialize_fn=registry[mat_name],
            target=target,
            effective_vars=effective_vars or {},
            existing_relation=existing,
            on_progress=on_progress,
        )

    if _first_build_would_replace_rows(context=context):
        return _first_build_over_existing_result(context=context)

    is_microbatch: bool = entry.incremental_mode == IncrementalMode.MICROBATCH
    is_full_refresh_microbatch: bool = is_microbatch and replaces_incremental_relation(
        materialization_type=entry.materialization_type, action=entry.action
    )

    if is_microbatch and entry.action in INCREMENTAL_ACTIONS:
        return execute_microbatch_entry(
            context=context,
            declared_columns=entry.declared_columns,
            on_progress=on_progress,
        )
    if is_full_refresh_microbatch:
        return execute_microbatch_entry(
            context=context,
            declared_columns=entry.declared_columns,
            is_full_refresh=True,
            on_progress=on_progress,
        )
    if entry.action in INCREMENTAL_ACTIONS:
        return execute_incremental_entry(
            context=context,
            declared_columns=entry.declared_columns,
        )
    if entry.action in DYNAMIC_ACTIONS:
        return execute_dynamic_entry(context=context)
    if entry.action == PlanAction.CREATE_VIEW:
        return execute_view_entry(context=context)
    if entry.action == PlanAction.SNAPSHOT:
        return execute_snapshot_entry(
            context=context,
            snapshots=snapshots,
            allow_snapshot_schema_change=allow_snapshot_schema_change,
        )
    return execute_table_entry(
        context=context,
        declared_columns=entry.declared_columns,
        promotion_mode=promotion_mode,
        is_full_refresh=entry.reason == PlanReason.FULL_REFRESH,
    )


def _first_build_would_replace_rows(*, context: ModelMaterializationContext) -> bool:
    """Whether an incremental planned as a first build would replace a relation that exists."""

    entry: ModelPlanEntry = context.entry
    return (
        entry.reason == PlanReason.FIRST_RUN
        and entry.materialization_type == MaterializationType.INCREMENTAL
        and cached_relation_exists(
            adapter=context.adapter,
            connection=context.connection,
            database=entry.destination.database,
            schema=entry.destination.schema,
            name=entry.destination.name,
        )
    )


def _first_build_over_existing_result(
    *, context: ModelMaterializationContext
) -> ModelExecutionResult:
    """Fail the model, leaving its existing rows untouched."""

    entry: ModelPlanEntry = context.entry
    relation: str = resolve_relation_location_qualified_name(
        adapter=context.adapter, location=entry.destination
    )
    return failed_result(
        ModelExecutionResult,
        model_name=entry.name,
        code=BUILD_FIRST_BUILD_OVER_EXISTING_CODE,
        reason=(
            f"incremental model '{entry.name}' was planned as a first build, but {relation} "
            "already exists; a first build would replace its rows, so nothing was changed"
        ),
        error_help=(
            "the plan did not see the existing table. To rebuild it from scratch on purpose, "
            f"run `sqb build --full-refresh --select {entry.name}`"
        ),
    )


def _assert_model_sql_ready_for_execution(entry: ModelPlanEntry) -> None:
    """Reject compiler markers immediately before materialization dispatch."""

    context: str = f"Model '{entry.name}' executable SQL"
    assert_no_unresolved_sql_markers(sql=entry.resolved_sql, context=context)
    _, has_intrinsics = resolve_cursor_intrinsics(sql=entry.resolved_sql)
    if has_intrinsics:
        raise ExecutorInputError(f"{context} contains unresolved cursor intrinsics")
    has_cursor_markers: bool = (
        MICROBATCH_START_SENTINEL in entry.resolved_sql
        or MICROBATCH_END_SENTINEL in entry.resolved_sql
    )
    runtime_resolved: bool = entry.incremental_mode == IncrementalMode.MICROBATCH or any(
        relation.is_runtime_owned for relation in entry.cursor_input_relations
    )
    if has_cursor_markers and not runtime_resolved:
        raise ExecutorInputError(f"{context} contains unresolved cursor markers")


def _plan_skip_reason(entry: ModelPlanEntry) -> str:
    if entry.reason == PlanReason.SOURCE_FRESHNESS_ERROR:
        return "Blocked by source freshness error"
    return entry.reason.value


def _plan_skip_error_code(entry: ModelPlanEntry) -> str | None:
    if entry.reason == PlanReason.SOURCE_FRESHNESS_ERROR:
        return BUILD_SOURCE_FRESHNESS_BLOCKED_CODE
    return None


def canonical_resource_kind(
    *, indexes: BuildIndexes, plan: PlanOutput, key: CompiledObjectKey
) -> str:
    """The kind the lifecycle records `key` as: a model's materialization, a source's load."""

    if key.resource_type == CompiledResourceType.MODEL:
        entry: ModelPlanEntry | None = indexes.model_entries_by_key.get(key)
        if entry is not None:
            return _model_execution_resource_kind(entry.materialization_type).value
    if key.resource_type == CompiledResourceType.SQL_TEST:
        return "test"
    if key.resource_type == CompiledResourceType.SOURCE:
        source: SourceEntry | None = plan.source_map.get(key.name)
        if source is not None:
            return load_resource_kind(source).value
    return str(key.resource_type)


def _model_execution_resource_kind(materialization_type: str) -> ExecutionResourceKind:
    if materialization_type == MaterializationType.VIEW:
        return ExecutionResourceKind.VIEW
    if materialization_type == MaterializationType.CUSTOM:
        return ExecutionResourceKind.CUSTOM
    if materialization_type == MaterializationType.SNAPSHOT:
        return ExecutionResourceKind.SNAPSHOT
    return ExecutionResourceKind.TABLE


def execute_build_test_node(
    *,
    test_entry: SqlTestPlanEntry | None,
    key: CompiledObjectKey,
    adapter: BaseAdapter,
    connection: Any,
    on_progress: Callable[[str], None] | None,
    timeouts: RunItemTimeouts | None,
) -> SqlTestExecutionResult:
    """Run the planned SQL unit test `key` in the build, logging its start and end."""

    if test_entry is None:
        return failed_result(
            SqlTestExecutionResult,
            reason="test entry not found",
            code=SQL_TEST_ENTRY_MISSING_CODE,
            test_name=key.name,
        )
    if on_progress is not None:
        on_progress(f"test: {test_entry.name}")
    log_debug_event(
        logger=_DEBUG_LOGGER,
        message="",
        sqlbuild_subject="test",
        sqlbuild_name=test_entry.name,
        sqlbuild_event="start",
    )
    start: float = time.monotonic()
    with diagnostics_context(
        sqlbuild_subject="test",
        sqlbuild_name=test_entry.name,
        sqlbuild_phase="run",
    ):
        result: SqlTestExecutionResult = execute_sql_test(
            test_entry=test_entry,
            adapter=adapter,
            connection=connection,
            quality_scope="model",
            timeouts=timeouts,
        )
    duration: int = int((time.monotonic() - start) * 1000)
    log_debug_event(
        logger=_DEBUG_LOGGER,
        message="",
        sqlbuild_subject="test",
        sqlbuild_name=test_entry.name,
        sqlbuild_event="complete",
        sqlbuild_status=result.outcome.lower(),
        sqlbuild_duration_ms=duration,
    )
    return result


def execute_build_function_node(
    *,
    function_entry: FunctionPlanEntry | None,
    key: CompiledObjectKey,
    adapter: BaseAdapter,
    connection: Any,
    on_progress: Callable[[str], None] | None,
    on_node_start: NodeStartCallback | None,
    run_id: str,
    query_change_tracking: bool,
    schema_prepared: bool,
) -> FunctionExecutionResult:
    """Create or replace the planned SQL function `key` in the build, timing it."""

    if function_entry is None:
        return failed_result(
            FunctionExecutionResult,
            reason="function entry not found",
            code=FUNCTION_ENTRY_MISSING_CODE,
            function_name=key.name,
            function_kind=str(key.resource_type),
        )
    if on_progress is not None:
        on_progress(f"{str(key.resource_type)}: {function_entry.name}")
    if on_node_start is not None:
        on_node_start(
            function_entry.name,
            resource_kind=ExecutionResourceKind(str(key.resource_type)),
        )
    start: float = time.monotonic()
    result: FunctionExecutionResult = execute_function(
        function_entry=function_entry,
        adapter=adapter,
        connection=connection,
        statement_recorder=StatementRecorder(),
        run_id=run_id,
        query_change_tracking=query_change_tracking,
        schema_prepared=schema_prepared,
    )
    duration: int = int((time.monotonic() - start) * 1000)
    return dataclasses.replace(result, duration_ms=duration)


def with_python_jobs(
    *,
    python_nodes: ScheduledPythonNodes | None,
    job_limits: Mapping[str, int],
    node_jobs: Mapping[CompiledObjectKey, tuple[str, ...]],
) -> tuple[Mapping[str, int], Mapping[CompiledObjectKey, tuple[str, ...]]]:
    """`job_limits` and `node_jobs` with each discovered item taking a job for its set."""

    if python_nodes is None:
        return job_limits, node_jobs
    items: dict[str, tuple[str, int]] = python_nodes.scheduled_jobs()
    jobs: dict[CompiledObjectKey, tuple[str, ...]] = dict(node_jobs)
    name: str
    job: str
    for name, (job, _) in items.items():
        jobs[CompiledObjectKey(resource_type=CompiledResourceType.PYTHON, name=name)] = (job,)
    return {**job_limits, **dict(items.values())}, jobs


def build_workers(
    *, concurrency: int, python_nodes: ScheduledPythonNodes | None, owner: int
) -> tuple[ThreadPoolExecutor, str]:
    """Name each pool so shutdown can join just this scheduler's workers."""

    kind: str = "sqlbuild-build" if python_nodes is None else ABANDONABLE_THREAD_PREFIX
    prefix: str = f"{kind}-{owner}"
    return ThreadPoolExecutor(max_workers=concurrency, thread_name_prefix=prefix), prefix


def shutdown_workers(*, pool: ThreadPoolExecutor, prefix: str, abandoned: bool) -> None:
    """Bound the SIGTERM join and keep live workers' connections open until exit."""

    terminating: bool = termination_requested()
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


def settle_python_steps(
    *,
    python_nodes: ScheduledPythonNodes,
    completions: queue.Queue[NodeCompletion],
    in_flight: Set[CompiledObjectKey],
    finish: Callable[[CompiledObjectKey], None],
) -> bool:
    """After a cancel, report Python steps ending within their grace; whether any still runs."""

    started: float = time.monotonic()
    deadline: float = started + CANCEL_GRACE_SECONDS
    while _running_python_steps(in_flight):
        cancel_running_statements()
        deadline = max(deadline, callbacks_deadline(_running_python_steps(in_flight)))
        if time.monotonic() >= deadline:
            break
        try:
            completion: NodeCompletion = completions.get(
                timeout=max(0.0, min(CANCEL_REPEAT_SECONDS, deadline - time.monotonic()))
            )
        except (queue.Empty, CommandTerminated):
            continue
        except KeyboardInterrupt:
            deadline = time.monotonic()
            break
        finish(completion.key)
        if completion.key.resource_type != CompiledResourceType.PYTHON:
            continue
        result: object = completion.result
        if (
            isinstance(result, PythonNodeExecutionResult)
            and result.status == PythonNodeStatus.SUCCESS
        ):
            python_nodes.complete_scheduled(result)
        else:
            error: BaseException | None = completion.error
            python_nodes.cancelled_scheduled(
                name=completion.key.name,
                external_work=error.external_work if isinstance(error, StepCancelled) else None,
            )
    running: tuple[str, ...] = _running_python_steps(in_flight)
    if not running:
        return False
    _ = sys.stderr.write(
        ABANDONED_STEPS_NOTICE.format(steps=", ".join(running), seconds=round(deadline - started))
    )
    python_nodes.abandon_scheduled(tuple((step, _stopping_note(step)) for step in running))
    return True


def completion_wait_seconds(
    *, in_flight: Set[CompiledObjectKey], polling_claims: bool
) -> float | None:
    """Wait until the next claim poll and, while a Python step runs, the build deadline."""

    waits: list[float] = [CLAIM_POLL_SECONDS] if polling_claims else []
    deadline: ExecutionDeadline | None = current_build_deadline()
    if deadline is not None and _running_python_steps(in_flight):
        waits.append(deadline.remaining_seconds)
    return min(waits, default=None)


def _stopping_note(step: str) -> str | None:
    """Why work an abandoned step started may still run, without waiting for its callbacks."""

    scope: CancelScope | None = running_step(node=step)
    return None if scope is None or not scope.ran_callbacks else scope.stopping_note()


def _running_python_steps(in_flight: Set[CompiledObjectKey]) -> tuple[str, ...]:
    return tuple(
        sorted(key.name for key in in_flight if key.resource_type == CompiledResourceType.PYTHON)
    )


def pass_through_nodes(
    *,
    selected: Set[CompiledObjectKey],
    ended: Set[CompiledObjectKey],
    upstream: Mapping[CompiledObjectKey, tuple[CompiledObjectKey, ...]],
    also_read: Iterable[CompiledObjectKey] = (),
) -> frozenset[CompiledObjectKey]:
    """Left-out nodes between a selected node still to run and a selected reader or `also_read`."""

    waits: dict[CompiledObjectKey, bool] = {}
    reads: Iterable[CompiledObjectKey] = chain(
        chain.from_iterable(map(upstream.get, selected, repeat(()))), also_read
    )
    stack: list[CompiledObjectKey] = [dep for dep in reads if dep not in selected]
    while stack:
        current: CompiledObjectKey = stack.pop()
        if current in waits:
            continue
        deps: tuple[CompiledObjectKey, ...] = upstream.get(current, ())
        pending: list[CompiledObjectKey] = [
            dep for dep in deps if dep not in selected and dep not in waits
        ]
        if pending:
            stack.extend((current, *pending))
            continue
        waits[current] = any(dep not in ended if dep in selected else waits[dep] for dep in deps)
    return frozenset(node for node, waiting in waits.items() if waiting)
