"""Execution helpers for Python check nodes."""

from __future__ import annotations

import logging
from collections.abc import Mapping
from threading import Event
from typing import Any

from dagnet.engine.main.stops_build import stops_build
from dagnet.provider.main.runtime import ProviderContainer, _empty_provider_container
from dagnet.python_nodes.types import PythonCheckSeverity
from dagnet.runtime.execution_limits.classes.cancel_scope import CancelScope
from dagnet.runtime.execution_limits.main.enforce_execution_deadline import (
    enforce_execution_deadline,
)
from dagnet.runtime.execution_limits.main.running_step_scope import running_step_scope
from dagnet.runtime.observability.classes.operation_lifecycle import publish_retry_scheduled

from sqlbuild._native import (
    BuildVerdicts,
    CostContext,
    DiscoveredCheckFunction,
    DiscoveredPythonNode,
    PythonNodeGraph,
    PythonNodeIdentity,
    output_node_scope,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.compiler.python_nodes.types import PythonNodeKind, SkipMode
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.node_results.main._direct_store import build_direct_node_result_store
from sqlbuild.executor.node_results.models import NodeResultRecord
from sqlbuild.executor.node_results.types import NodeResultStatus
from sqlbuild.executor.python_nodes._helpers.fingerprinting import (
    try_write_python_node_identity_fingerprint,
)
from sqlbuild.executor.python_nodes._helpers.node_warehouse import node_runtime
from sqlbuild.executor.python_nodes._helpers.relation_guard import build_python_node_relation_guard
from sqlbuild.executor.python_nodes._helpers.results import (
    loader_python_result,
    normalize_python_check_return,
)
from sqlbuild.executor.python_nodes._helpers.step_cancel import cancel_scope
from sqlbuild.executor.python_nodes.models import (
    CheckContext,
    PythonCheckCallbacks,
    PythonCheckExecutionResult,
    PythonCheckResult,
    PythonNodeExecutionResult,
    PythonNodeRunState,
    PythonNodeRuntime,
)
from sqlbuild.provider.main.runtime import invoke_with_providers
from sqlbuild.runtime.observability.classes.operation_lifecycle import OperationLifecycle
from sqlbuild.runtime.observability.classes.resource_attempt_lifecycle import (
    ResourceAttemptLifecycle,
)


def execute_python_check_nodes(
    *,
    check_functions: tuple[DiscoveredCheckFunction, ...],
    python_graph: PythonNodeGraph,
    upstream_python_results: tuple[PythonNodeExecutionResult, ...],
    upstream_load_results: tuple[LoadExecutionResult, ...],
    runtime: PythonNodeRuntime,
    run_state: PythonNodeRunState,
    verdicts: BuildVerdicts,
    upstream_load_results_by_loader_name: Mapping[str, LoadExecutionResult] | None = None,
    callbacks: PythonCheckCallbacks | None = None,
    require_upstream_results: bool = True,
) -> tuple[PythonCheckExecutionResult, ...]:
    """Execute check nodes after their selected Python dependencies have completed."""

    resolved_callbacks: PythonCheckCallbacks = callbacks or PythonCheckCallbacks()
    adapter: BaseAdapter = runtime.adapter
    connection: Any = runtime.connection
    default_database: str | None = runtime.default_database
    default_schema: str | None = runtime.default_schema
    python_results_by_name: dict[str, PythonNodeExecutionResult] = {
        result.node_name: result for result in upstream_python_results
    }
    loader_results_by_name: dict[str, PythonNodeExecutionResult] = {
        result.source_name: loader_python_result(
            result=result, node_name=result.source_name, payload=result
        )
        for result in upstream_load_results
    }
    if upstream_load_results_by_loader_name is not None:
        loader_results_by_name.update(
            {
                loader_name: loader_python_result(
                    result=result, node_name=loader_name, payload=result
                )
                for loader_name, result in upstream_load_results_by_loader_name.items()
            }
        )
    selected_check_names: frozenset[str] = frozenset(check.name for check in check_functions)
    resolved_result_store: Any | None = (
        runtime.result_store
        if runtime.result_store is not None
        else (
            build_direct_node_result_store(
                adapter=adapter,
                connection=connection,
                database=default_database,
                schema=default_schema,
                target_config=runtime.target_config,
                read_also=(runtime.resolved_loader_location,),
            )
            if runtime.persist_node_results
            else None
        )
    )
    results: list[PythonCheckExecutionResult] = []
    check_function: DiscoveredCheckFunction
    for check_function in check_functions:
        if require_upstream_results:
            _require_upstream_results(
                upstream_names=python_graph.upstream_deps.get(check_function.name, ()),
                selected_check_names=selected_check_names,
                python_results_by_name=python_results_by_name,
                loader_results_by_name=loader_results_by_name,
            )
        blocked: PythonCheckExecutionResult | None = _blocked_check_result(
            check=check_function, verdicts=verdicts
        )
        result: PythonCheckExecutionResult = _execute_one_python_check(
            check_function=check_function,
            blocked=blocked,
            python_graph=python_graph,
            runtime=runtime,
            run_state=run_state,
            result_store=resolved_result_store,
            callbacks=resolved_callbacks,
        )
        results.append(result)
    return tuple(results)


def _execute_one_python_check(
    *,
    check_function: DiscoveredCheckFunction,
    blocked: PythonCheckExecutionResult | None,
    python_graph: PythonNodeGraph,
    runtime: PythonNodeRuntime,
    run_state: PythonNodeRunState,
    result_store: Any | None,
    callbacks: PythonCheckCallbacks,
) -> PythonCheckExecutionResult:
    if blocked is None:
        runtime, warehouse_failure = node_runtime(runtime=runtime, name=check_function.name)
        blocked = (
            None
            if warehouse_failure is None
            else PythonCheckExecutionResult(
                node_name=check_function.name,
                passed=False,
                severity=PythonCheckSeverity.ERROR,
                error_message=warehouse_failure,
            )
        )
    adapter: BaseAdapter = runtime.adapter
    providers: ProviderContainer | None = runtime.providers
    with (
        output_node_scope(f"check:{check_function.name}"),
        CostContext.resource_scope(
            resource_type=PythonNodeKind.CHECK.value,
            resource_name=check_function.name,
        ),
        ResourceAttemptLifecycle(
            resource_id=f"check:{check_function.name}",
            resource_kind="check",
            resource_name=check_function.name,
            run_id=runtime.run_id,
        ) as lifecycle,
    ):
        if blocked is None:
            if callbacks.on_check_start is not None:
                callbacks.on_check_start(check_function.name)
            node: DiscoveredPythonNode = python_graph.nodes_by_name[check_function.name]
            warnings: list[str] = []
            recorder: StatementRecorder = StatementRecorder()
            context: CheckContext = CheckContext(
                adapter=adapter,
                connection_config=runtime.connection_config,
                connection=runtime.connection,
                run_id=runtime.run_id,
                target=runtime.target,
                vars=runtime.vars,
                is_reload=runtime.is_reload,
                logger=callbacks.logger
                or logging.getLogger(f"sqlbuild.check.{check_function.name}"),
                statement_recorder=recorder,
                run_state=run_state,
                result_store=result_store,
                target_config=runtime.target_config,
                default_database=runtime.default_database,
                default_schema=runtime.default_schema,
                relation_targets=runtime.resolved_relation_targets,
                allowed_sql_refs=frozenset(node.sql_deps),
                relation_guard=build_python_node_relation_guard(
                    owner_label=f"check '{check_function.name}'",
                    runtime=runtime,
                    warnings=warnings,
                ),
                providers=providers if providers is not None else _empty_provider_container(),
                start_cursor_ts=runtime.start_cursor_ts,
                end_cursor_ts=runtime.end_cursor_ts,
                start_cursor_int=runtime.start_cursor_int,
                end_cursor_int=runtime.end_cursor_int,
            )
            try:
                with OperationLifecycle(
                    operation_kind="quality", operation_name="python_check"
                ) as operation:
                    returned: object = _invoke_check(
                        check_function=check_function,
                        context=context,
                        providers=providers,
                        retry=runtime.job_retries.get(f"check:{check_function.name}", (1, 0)),
                        scope=cancel_scope(
                            name=check_function.name,
                            declared=None,
                            runtime=runtime,
                            recorder=recorder,
                        ),
                    )
                    check_result: PythonCheckResult = normalize_python_check_return(
                        returned=returned,
                        default_severity=check_function.severity,
                    )
                    severity: PythonCheckSeverity = check_result.severity or check_function.severity
                    if not check_result.passed and severity == PythonCheckSeverity.ERROR:
                        operation.failed()
                result: PythonCheckExecutionResult = PythonCheckExecutionResult(
                    node_name=check_function.name,
                    passed=check_result.passed,
                    severity=severity,
                    message=check_result.message,
                    metadata=check_result.metadata,
                    warning_messages=tuple(warnings),
                )
            except Exception as error:
                result = PythonCheckExecutionResult(
                    node_name=check_function.name,
                    passed=False,
                    severity=PythonCheckSeverity.ERROR,
                    error_message=str(error),
                    warning_messages=tuple(warnings),
                )
        else:
            result = blocked
        _persist_check_result(result_store=result_store, result=result, run_id=runtime.run_id)
        if result.failed:
            lifecycle.failed()
        elif result.skip_mode is not None:
            lifecycle.skipped(
                skip_code="explicit" if result.skip_mode == SkipMode.HARD else "fan_in",
                skip_mode=result.skip_mode.value,
            )
        elif blocked is None:
            identity: PythonNodeIdentity | None = python_graph.nodes_by_name[
                check_function.name
            ].identity
            if callbacks.identity_recorder is not None:
                callbacks.identity_recorder(identity=identity, _target_name=None)
            else:
                try_write_python_node_identity_fingerprint(
                    identity=identity,
                    adapter=adapter,
                    connection=runtime.connection,
                    run_id=runtime.run_id,
                    database=runtime.default_database,
                    schema=runtime.default_schema,
                )
    if callbacks.on_check_complete is not None:
        callbacks.on_check_complete(result)
    return result


def _invoke_check(
    *,
    check_function: DiscoveredCheckFunction,
    context: CheckContext,
    providers: ProviderContainer | None,
    retry: tuple[int, int],
    scope: CancelScope,
) -> object:
    """The check's return, rerun after an exception as its job's `[retry]` allows until a cancel or
    the deadline stops it."""

    attempts, delay_seconds = retry
    attempt: int = 1
    while True:
        try:
            return invoke_with_providers(
                function=check_function.function, context=context, providers=providers
            )
        except Exception as error:
            if attempt >= attempts or stops_build(error):
                raise
            publish_retry_scheduled(
                failed_attempt_number=attempt,
                next_attempt_number=attempt + 1,
                delay_ms=delay_seconds * 1000,
                error=error,
            )
        wake: Event = Event()
        with running_step_scope(scope=scope), scope.on_cancel(wake.set):
            wake.wait(delay_seconds)
        if scope.cancelled:
            raise KeyboardInterrupt
        enforce_execution_deadline()
        attempt += 1


def _persist_check_result(
    *, result_store: Any | None, result: PythonCheckExecutionResult, run_id: str
) -> None:
    if result_store is None:
        return
    status: NodeResultStatus = (
        NodeResultStatus.SUCCESS
        if result.passed
        else NodeResultStatus.SKIPPED
        if result.skip_mode is not None
        else NodeResultStatus.WARN
        if result.warned
        else NodeResultStatus.FAILED
    )
    result_store.write(
        NodeResultRecord(
            node_type=PythonNodeKind.CHECK.value,
            node_name=result.node_name,
            target_database=result_store.database,
            target_schema=result_store.schema,
            target_name=None,
            run_id=run_id,
            status=status.value,
            payload=None,
            metadata=result.metadata,
            error_message=result.error_message or result.message,
            materialized=None,
        )
    )


def _require_upstream_results(
    *,
    upstream_names: tuple[str, ...],
    selected_check_names: frozenset[str],
    python_results_by_name: Mapping[str, PythonNodeExecutionResult],
    loader_results_by_name: Mapping[str, PythonNodeExecutionResult],
) -> None:
    """Raise when a check's upstream outside the selected checks has no result to check."""

    upstream_name: str
    for upstream_name in upstream_names:
        if upstream_name in selected_check_names:
            continue
        if (
            upstream_name not in python_results_by_name
            and upstream_name not in loader_results_by_name
        ):
            raise ExecutorInputError(
                f"Python check dependency '{upstream_name}' did not run before check execution"
            )


def _blocked_check_result(
    *, check: DiscoveredCheckFunction, verdicts: BuildVerdicts
) -> PythonCheckExecutionResult | None:
    """Why a check does not run: a hard skip off its targets, or an error, soft skip or warning."""

    off_target: str | None = verdicts.off_target(check.name)
    if off_target is not None:
        return PythonCheckExecutionResult(
            node_name=check.name,
            passed=False,
            severity=check.severity,
            message=off_target,
            skip_mode=SkipMode.HARD,
        )
    skip: tuple[str, str, bool] | None = verdicts.skip_check(check.name)
    if skip is None:
        return None
    reason, mode, failed = skip
    if failed:
        return PythonCheckExecutionResult(
            node_name=check.name,
            passed=False,
            severity=PythonCheckSeverity.ERROR,
            error_message=reason,
        )
    if mode == SkipMode.SOFT:
        return PythonCheckExecutionResult(
            node_name=check.name,
            passed=False,
            severity=check.severity,
            message=reason,
            skip_mode=SkipMode.SOFT,
        )
    return PythonCheckExecutionResult(
        node_name=check.name, passed=False, severity=PythonCheckSeverity.WARN, message=reason
    )
