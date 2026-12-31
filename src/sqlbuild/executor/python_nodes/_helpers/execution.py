"""Serial executor helpers for Python asset nodes."""

from __future__ import annotations

import functools
import logging
import time
from collections.abc import Callable
from dataclasses import replace
from threading import Event
from typing import Any

from dagnet.engine.main.stops_build import stops_build
from dagnet.provider.main.runtime import ProviderContainer, _empty_provider_container
from dagnet.python_nodes.main.calculate_retry_delay import calculate_retry_delay
from dagnet.python_nodes.main.read_asset_definition import read_asset_definition
from dagnet.python_nodes.models import NodeSetRef, RetryPolicy
from dagnet.runtime.execution_limits.classes.cancel_scope import CancelScope
from dagnet.runtime.execution_limits.exceptions import ExecutionDurationLimitError
from dagnet.runtime.execution_limits.main.bookkeeping_statements import bookkeeping_statements
from dagnet.runtime.execution_limits.main.enforce_execution_deadline import (
    enforce_execution_deadline,
)
from dagnet.runtime.observability.classes.operation_lifecycle import publish_retry_scheduled

from sqlbuild._native import BuildVerdicts, CostContext, output_node_scope
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import LifeCycleEvent
from sqlbuild.compiler.python_nodes.types import (
    PythonNodeKind,
    PythonNodeStatus,
    SkipMode,
)
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.build.constants import (
    BUILD_RESULT_UNRECORDED_CODE,
    BUILD_UNKNOWN_RESOURCE_FAILED_CODE,
    BUILD_UPSTREAM_NEVER_BUILT_CODE,
    BUILD_WORKER_FAILED_CODE,
)
from sqlbuild.executor.node_results.main._direct_store import build_direct_node_result_store
from sqlbuild.executor.node_results.models import NodeResultRecord
from sqlbuild.executor.python_nodes._helpers.discovered_items import (
    discovered_context,
    item_args,
    placeholder_failure,
)
from sqlbuild.executor.python_nodes._helpers.node_warehouse import node_runtime
from sqlbuild.executor.python_nodes._helpers.relation_guard import build_python_node_relation_guard
from sqlbuild.executor.python_nodes._helpers.results import (
    build_python_node_failure_result,
    normalize_python_node_return,
)
from sqlbuild.executor.python_nodes._helpers.step_cancel import cancel_scope, run_cancellable
from sqlbuild.executor.python_nodes.constants import NODE_LOG_LINES_KEPT, RESULT_UNRECORDED_REASON
from sqlbuild.executor.python_nodes.models import (
    AssetContext,
    PythonNodeExecutionResult,
    PythonNodeRunState,
    PythonNodeRuntime,
)
from sqlbuild.executor.python_nodes.types import ExecutablePythonNode, OwnedResultCallback
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.provider.main.runtime import invoke_with_providers
from sqlbuild.python_nodes.models import SqlResourceRef
from sqlbuild.runtime.observability.classes.operation_lifecycle import (
    OperationLifecycle,
)
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)

_LOGGER: logging.Logger = logging.getLogger("sqlbuild.execution")


def execute_ready_python_node(
    *,
    node: ExecutablePythonNode,
    upstream_results: tuple[PythonNodeExecutionResult, ...],
    verdicts: BuildVerdicts,
    runtime: PythonNodeRuntime,
    statement_recorder: StatementRecorder,
    logger: logging.Logger | None = None,
    run_state: PythonNodeRunState | None = None,
    sleep: Callable[[float], None] | None = None,
    monotonic: Callable[[], float] = time.monotonic,
    on_result: OwnedResultCallback | None = None,
) -> PythonNodeExecutionResult:
    """Execute one scheduler-ready asset node."""

    return _execute_ready_node(
        node=node,
        upstream_results=upstream_results,
        verdicts=verdicts,
        runtime=runtime,
        statement_recorder=statement_recorder,
        logger=logger,
        run_state=run_state if run_state is not None else PythonNodeRunState(),
        sleep=sleep,
        monotonic=monotonic,
        on_result=on_result,
    )


def _execute_ready_node(
    *,
    node: ExecutablePythonNode,
    upstream_results: tuple[PythonNodeExecutionResult, ...],
    verdicts: BuildVerdicts,
    runtime: PythonNodeRuntime,
    statement_recorder: StatementRecorder,
    logger: logging.Logger | None,
    run_state: PythonNodeRunState,
    sleep: Callable[[float], None] | None,
    monotonic: Callable[[], float],
    on_result: OwnedResultCallback | None,
) -> PythonNodeExecutionResult:
    node_kind: PythonNodeKind = PythonNodeKind.ASSET
    result_store: Any | None = (
        runtime.result_store
        if runtime.result_store is not None
        else (
            build_direct_node_result_store(
                adapter=runtime.adapter,
                connection=runtime.connection,
                database=runtime.default_database,
                schema=runtime.default_schema,
                target_config=runtime.target_config,
                read_also=(runtime.resolved_loader_location,),
            )
            if runtime.persist_node_results
            else None
        )
    )
    with (
        output_node_scope(f"{node_kind.value}:{node.name}"),
        CostContext.resource_scope(
            resource_type=node_kind.value,
            resource_name=node.name,
            phase="execute",
        ),
    ):
        recorder: StatementRecorder = StatementRecorder(
            events=statement_recorder.events,
            on_log=None if runtime.on_log is None else functools.partial(runtime.on_log, node.name),
        )
        with ResourceAttemptLifecycle(
            resource_id=f"{node_kind.value}:{node.name}",
            resource_kind=node_kind.value,
            resource_name=node.name,
            run_id=runtime.run_id,
        ) as lifecycle:
            outcome, skip_code = _execute_ready_node_in_cost_scope(
                node=node,
                upstream_results=upstream_results,
                verdicts=verdicts,
                runtime=runtime,
                statement_recorder=recorder,
                logger=logger,
                run_state=run_state,
                result_store=result_store,
                sleep=sleep,
                monotonic=monotonic,
            )
            logged: tuple[LifeCycleEvent, ...] = _logged_events(recorder)
            result: PythonNodeExecutionResult = replace(
                outcome,
                lifecycle_events=logged,
                dropped_log_lines=max(0, len(logged) - NODE_LOG_LINES_KEPT),
            )
            if on_result is not None:
                on_result(node=node, result=result)
            if result.status == PythonNodeStatus.SKIPPED:
                lifecycle.skipped(
                    skip_code=skip_code or "explicit",
                    skip_mode=result.skip_mode.value if result.skip_mode is not None else None,
                    cause=None
                    if skip_code is None
                    else verdicts.skip_cause(f"{node_kind.value}:{node.name}"),
                )
            elif result.status == PythonNodeStatus.FAILED:
                lifecycle.failed(error_code=None if result.failure is None else result.failure.code)
            return result


def _logged_events(recorder: StatementRecorder) -> tuple[LifeCycleEvent, ...]:
    """The node's `ctx.log` lines, the only events its result carries."""

    return tuple(event for event in recorder.snapshot() if event.level is not None)


def _execute_ready_node_in_cost_scope(
    *,
    node: ExecutablePythonNode,
    upstream_results: tuple[PythonNodeExecutionResult, ...],
    verdicts: BuildVerdicts,
    runtime: PythonNodeRuntime,
    statement_recorder: StatementRecorder,
    logger: logging.Logger | None,
    run_state: PythonNodeRunState,
    result_store: Any | None,
    sleep: Callable[[float], None] | None,
    monotonic: Callable[[], float],
) -> tuple[PythonNodeExecutionResult, str | None]:
    node_kind: PythonNodeKind = PythonNodeKind.ASSET
    run_id: str = runtime.run_id
    providers: ProviderContainer | None = runtime.providers
    off_target: str | None = verdicts.off_target(node.name)
    if off_target is not None:
        result: PythonNodeExecutionResult = PythonNodeExecutionResult(
            node_name=node.name,
            kind=node_kind,
            status=PythonNodeStatus.SKIPPED,
            skip_mode=SkipMode.HARD,
            skip_reason=off_target,
        )
        result = _persist_python_node_result(
            result_store=result_store, result=result, run_id=run_id
        )
        return result, None
    skip: tuple[str, str, str] | None = verdicts.skip_node(node.name)
    if skip is not None:
        reason, mode, root = skip
        result = PythonNodeExecutionResult(
            node_name=node.name,
            kind=node_kind,
            status=PythonNodeStatus.SKIPPED,
            skip_mode=SkipMode(mode),
            skip_reason=reason,
            skipped_because_of=root,
        )
        result = _persist_python_node_result(
            result_store=result_store, result=result, run_id=run_id
        )
        return result, "dependency" if result.skip_mode == SkipMode.HARD else "fan_in"
    runtime, warehouse_failure = node_runtime(runtime=runtime, name=node.name)
    if warehouse_failure is not None:
        result = failed_result(
            PythonNodeExecutionResult,
            reason=warehouse_failure,
            code=BUILD_WORKER_FAILED_CODE,
            node_name=node.name,
            kind=node_kind,
        )
        result = _persist_python_node_result(
            result_store=result_store, result=result, run_id=run_id
        )
        return result, None
    never_discovered: str | None = placeholder_failure(node)
    if never_discovered is not None:
        result = failed_result(
            PythonNodeExecutionResult,
            reason=never_discovered,
            code=BUILD_UNKNOWN_RESOURCE_FAILED_CODE,
            node_name=node.name,
            kind=node_kind,
        )
        result = _persist_python_node_result(
            result_store=result_store, result=result, run_id=run_id
        )
        return result, None
    warnings: list[str] = []
    scope: CancelScope = cancel_scope(
        name=node.name,
        declared=read_asset_definition(node.function),
        runtime=runtime,
        recorder=statement_recorder,
    )
    context: AssetContext = _build_context(
        node=node,
        node_kind=node_kind,
        runtime=runtime,
        statement_recorder=statement_recorder,
        logger=logger,
        run_state=run_state,
        result_store=result_store,
        warnings=warnings,
        scope=scope,
    )
    missing: str | None = _missing_upstream_result(
        node=node, node_kind=node_kind, context=context, upstream_results=upstream_results
    )
    if missing is not None:
        result = failed_result(
            PythonNodeExecutionResult,
            reason=missing,
            code=BUILD_UPSTREAM_NEVER_BUILT_CODE,
            node_name=node.name,
            kind=node_kind,
        )
        result = _persist_python_node_result(
            result_store=result_store, result=result, run_id=run_id
        )
        return result, None
    if runtime.on_start is not None:
        runtime.on_start(node.name)
    try:
        result: PythonNodeExecutionResult = run_cancellable(
            scope=scope,
            call=lambda: _call_node_with_retry(
                node=node,
                context=context,
                providers=providers,
                retry_policy=node.retry
                or _job_retry_policy(runtime.job_retries.get(f"{node_kind.value}:{node.name}")),
                scope=scope,
                sleep=sleep,
                monotonic=monotonic,
            ),
        )
    except Exception as error:
        result = build_python_node_failure_result(
            node_name=node.name,
            kind=node_kind,
            error=error,
        )
        result = replace(result, warning_messages=tuple(warnings))
        result = _persist_python_node_result(
            result_store=result_store, result=result, run_id=run_id
        )
        return result, None
    if runtime.on_returned is not None:
        runtime.on_returned(node.name)
    result = replace(result, warning_messages=tuple(warnings))
    result = _persist_python_node_result(result_store=result_store, result=result, run_id=run_id)
    return result, "explicit" if result.status == PythonNodeStatus.SKIPPED else None


def _persist_python_node_result(
    *, result_store: Any | None, result: PythonNodeExecutionResult, run_id: str
) -> PythonNodeExecutionResult:
    """`result` once recorded; a succeeded node whose result can't be recorded fails, naming why."""

    if result_store is None:
        return result
    with bookkeeping_statements():
        try:
            result_store.write(
                _result_record(result_store=result_store, result=result, run_id=run_id)
            )
        except ExecutionDurationLimitError:
            raise
        except Exception as error:
            if result.status != PythonNodeStatus.SUCCESS:
                _LOGGER.warning("could not record %s's result: %s", result.node_name, error)
                return result
            unrecorded: PythonNodeExecutionResult = failed_result(
                result,
                reason=RESULT_UNRECORDED_REASON,
                error=error,
                code=BUILD_RESULT_UNRECORDED_CODE,
                payload=None,
            )
            try:
                result_store.write(
                    _result_record(result_store=result_store, result=unrecorded, run_id=run_id)
                )
            except ExecutionDurationLimitError:
                raise
            except Exception as second:  # noqa: BLE001 - the node already fails for the first
                _LOGGER.debug("recording why a node's result is missing also failed: %s", second)
            return unrecorded
    return result


def _result_record(
    *, result_store: Any, result: PythonNodeExecutionResult, run_id: str
) -> NodeResultRecord:
    return NodeResultRecord(
        node_type=result.kind.value,
        node_name=result.node_name,
        target_database=result_store.database,
        target_schema=result_store.schema,
        target_name=None,
        run_id=run_id,
        status=result.status.value,
        payload=result.payload,
        metadata=result.metadata,
        error_message=result.error_message or result.skip_reason,
        materialized=result.materialized,
    )


def _job_retry_policy(retry: tuple[int, int] | None) -> RetryPolicy | None:
    """A job's `[retry]` as a policy: each rerun `delay_seconds` after the last."""

    if retry is None:
        return None
    attempts, delay_seconds = retry
    return RetryPolicy(
        max_attempts=attempts,
        initial_delay_seconds=delay_seconds,
        backoff_multiplier=1,
        max_delay_seconds=None,
        jitter=False,
    )


def _call_node_with_retry(
    *,
    node: ExecutablePythonNode,
    context: AssetContext,
    providers: ProviderContainer | None,
    retry_policy: RetryPolicy | None,
    scope: CancelScope,
    sleep: Callable[[float], None] | None,
    monotonic: Callable[[], float],
) -> PythonNodeExecutionResult:
    """Run the asset, retrying as its policy allows until a cancel or the deadline stops it."""

    node_kind: PythonNodeKind = PythonNodeKind.ASSET
    if retry_policy is None:
        with (
            output_node_scope(f"{node_kind.value}:{node.name}"),
            CostContext.resource_scope(
                resource_type=node_kind.value,
                resource_name=node.name,
                phase="execute",
                attempt=1,
            ),
        ):
            with OperationLifecycle(
                operation_kind="python_node",
                operation_name=f"python_{node_kind.value}",
                metadata={"attempt_number": 1},
            ) as operation:
                returned: object = invoke_with_providers(
                    function=node.function,
                    context=context,
                    providers=providers,
                    supplied_kwargs=item_args(node),
                )
                result: PythonNodeExecutionResult = normalize_python_node_return(
                    node_name=node.name,
                    kind=node_kind,
                    returned=returned,
                )
                if result.status == PythonNodeStatus.FAILED:
                    operation.failed()
                return result
    start_time: float = monotonic()
    attempt: int = 1
    while True:
        retry_error: BaseException | None = None
        delay_seconds: float | None = None
        with (
            output_node_scope(f"{node_kind.value}:{node.name}"),
            CostContext.resource_scope(
                resource_type=node_kind.value,
                resource_name=node.name,
                phase="execute",
                attempt=attempt,
            ),
        ):
            with OperationLifecycle(
                operation_kind="python_node",
                operation_name=f"python_{node_kind.value}",
                metadata={"attempt_number": attempt},
            ) as operation:
                try:
                    returned = invoke_with_providers(
                        function=node.function,
                        context=context,
                        providers=providers,
                        supplied_kwargs=item_args(node),
                    )
                except retry_policy.retry_on as error:
                    retry_error = error
                    operation.failed(error=error)
                    if (
                        attempt >= retry_policy.max_attempts
                        or context.cancelled
                        or stops_build(error)
                    ):
                        raise
                    delay_seconds = calculate_retry_delay(
                        retry_policy=retry_policy,
                        retry_index=attempt - 1,
                    )
                    if retry_policy.max_elapsed_seconds is not None:
                        elapsed_seconds: float = monotonic() - start_time
                        if elapsed_seconds + delay_seconds > retry_policy.max_elapsed_seconds:
                            raise
                    publish_retry_scheduled(
                        failed_attempt_number=attempt,
                        next_attempt_number=attempt + 1,
                        delay_ms=max(0, round(delay_seconds * 1000)),
                        error=error,
                    )
                else:
                    result = normalize_python_node_return(
                        node_name=node.name,
                        kind=node_kind,
                        returned=returned,
                    )
                    if result.status == PythonNodeStatus.FAILED:
                        operation.failed()
                    return result
        if retry_error is None or delay_seconds is None:
            raise ExecutorInputError("Python retry attempt ended without a retry decision")
        if sleep is None:
            wake: Event = Event()
            with scope.on_cancel(wake.set):
                wake.wait(delay_seconds)
        else:
            sleep(delay_seconds)
        if scope.cancelled:
            raise KeyboardInterrupt
        enforce_execution_deadline()
        attempt += 1


def _missing_upstream_result(
    *,
    node: ExecutablePythonNode,
    node_kind: PythonNodeKind,
    context: AssetContext,
    upstream_results: tuple[PythonNodeExecutionResult, ...],
) -> str | None:
    """Why the node cannot run: a Python upstream outside this run that has never succeeded."""

    python_dependencies: tuple[Callable[..., object], ...] = tuple(
        dependency
        for dependency in node.depends_on
        if not isinstance(dependency, (SqlResourceRef, NodeSetRef))
    )
    if len(upstream_results) == len(python_dependencies):
        return None
    in_run: frozenset[str] = frozenset(result.node_name for result in upstream_results)
    for dependency in python_dependencies:
        kind, name = context.result_dependency_identity(dependency)
        if name in in_run or context.result_of(node_function=dependency, default=None) is not None:
            continue
        both: str = f"'sqb build --select +{node_kind.value}:{node.name}'"
        if kind == PythonNodeKind.LOADER.value:
            return (
                f"Upstream loader '{name}' has no successful result to read. Build it with {both}."
            )
        return (
            f"Upstream {kind} '{name}' has no successful result to read. Build it first with "
            f"'sqb build --select {kind}:{name}', or build both with {both}."
        )
    return None


def _build_context(
    *,
    node: ExecutablePythonNode,
    node_kind: PythonNodeKind,
    runtime: PythonNodeRuntime,
    statement_recorder: StatementRecorder,
    logger: logging.Logger | None,
    run_state: PythonNodeRunState,
    result_store: Any | None,
    warnings: list[str],
    scope: CancelScope,
) -> AssetContext:
    context_logger: logging.Logger = logger or logging.getLogger(
        f"sqlbuild.{node_kind.value}.{node.name}"
    )
    allowed_sql_refs: frozenset[SqlResourceRef] = frozenset(
        dependency for dependency in node.depends_on if isinstance(dependency, SqlResourceRef)
    )
    providers: ProviderContainer = (
        runtime.providers if runtime.providers is not None else _empty_provider_container()
    )
    return AssetContext(
        adapter=runtime.adapter,
        connection_config=runtime.connection_config,
        connection=runtime.connection,
        run_id=runtime.run_id,
        target=runtime.target,
        vars=runtime.vars,
        is_reload=runtime.is_reload,
        logger=context_logger,
        statement_recorder=statement_recorder,
        run_state=run_state,
        result_store=result_store,
        target_config=runtime.target_config,
        default_database=runtime.default_database,
        default_schema=runtime.default_schema,
        relation_targets=runtime.resolved_relation_targets,
        allowed_sql_refs=allowed_sql_refs,
        relation_guard=build_python_node_relation_guard(
            owner_label=f"{node_kind.value} '{node.name}'", runtime=runtime, warnings=warnings
        ),
        providers=providers,
        start_cursor_ts=runtime.start_cursor_ts,
        end_cursor_ts=runtime.end_cursor_ts,
        start_cursor_int=runtime.start_cursor_int,
        end_cursor_int=runtime.end_cursor_int,
        discovered=discovered_context(node),
        chain_run_id=runtime.chain_run_id,
        cancel_scope=scope,
    )
