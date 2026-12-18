"""Execute a project hook phase on its own connection."""

from __future__ import annotations

import logging
import math
import time
from collections.abc import Mapping
from contextlib import AbstractContextManager, nullcontext
from typing import Any

from sqlbuild._native import (
    FunctionPlanEntry,
    PlanOutput,
    PythonHookEntry,
    SqlHookEntry,
    TargetSettings,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.compiler.compile.types import FunctionLanguage
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.build.models import FunctionExecutionResult
from sqlbuild.executor.functions.main._register_python_function import register_python_function
from sqlbuild.executor.run._helpers.execution.hooks import execute_hooks
from sqlbuild.executor.run.constants import POST_RUN_DEADLINE_GRACE_SECONDS
from sqlbuild.executor.run.models import HookRelationLookup, HookRunContext
from sqlbuild.executor.run.types import HookPhase
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.provider.main.runtime import ProviderContainer
from sqlbuild.runtime.execution_limits.main.current_build_deadline import current_build_deadline
from sqlbuild.runtime.execution_limits.main.execution_deadline_scope import execution_deadline_scope
from sqlbuild.runtime.execution_limits.main.execution_deadlines_suspended import (
    execution_deadlines_suspended,
)
from sqlbuild.runtime.execution_limits.models import ExecutionDeadline


def execute_run_hooks(
    *,
    plan: PlanOutput,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    run_id: str,
    target: str | None,
    target_config: TargetSettings,
    effective_vars: Mapping[str, object],
    providers: ProviderContainer,
    phase: str,
    failed: bool,
) -> None:
    """Run one phase's hooks; post_run after `max_duration` stopped the build gets a short grace."""

    hooks: tuple[SqlHookEntry | PythonHookEntry, ...] = (
        plan.failed_run_hooks if failed else plan.run_hooks
    )[phase]
    warnings: list[str] = []
    context: HookRunContext = HookRunContext(
        run_failed=failed,
        run_id=run_id,
        target=target,
        target_config=target_config,
        effective_vars=effective_vars,
        providers=providers,
        relation_lookup=HookRelationLookup(
            model_locations=plan.model_locations,
            seed_locations=plan.seed_locations,
            source_map=plan.python_source_read_map,
        ),
        enforce_explicit_references=plan.enforce_explicit_references,
        warnings=warnings,
    )
    hook_phase: HookPhase = HookPhase(phase)
    deadline: ExecutionDeadline | None = current_build_deadline()
    stopped: bool = (
        hook_phase is HookPhase.POST_RUN
        and deadline is not None
        and deadline.remaining_seconds == 0
    )
    with (
        execution_deadlines_suspended() if stopped else nullcontext(),
        _post_run_grace(deadline) if stopped and deadline is not None else nullcontext(),
    ):
        connection: Any = adapter.connect(connection_config)
        try:
            _ = _register_connection_functions(plan=plan, adapter=adapter, connection=connection)
            _ = execute_hooks(
                connection=connection,
                adapter=adapter,
                hooks=hooks,
                phase=hook_phase,
                hook_functions=plan.hook_functions,
                hook_run=context,
            )
        except Exception as exc:
            raise ExecutorInputError(f"{phase} failed: {exc}") from exc
        finally:
            adapter.close(connection)
            for warning in warnings:
                logging.getLogger(__name__).warning("%s", warning)


def _register_connection_functions(
    *, plan: PlanOutput, adapter: BaseAdapter, connection: Any
) -> None:
    """Register the build's Python functions per connection; one that fails is only skipped."""

    if adapter.persists_python_functions():
        return
    entry: FunctionPlanEntry
    for entry in (*plan.connection_functions, *plan.function_entries):
        if entry.language != FunctionLanguage.PYTHON:
            continue
        result: FunctionExecutionResult = register_python_function(
            adapter=adapter, connection=connection, function_entry=entry
        )
        if result.status != ExecutionStatus.SUCCESS:
            logging.getLogger(__name__).warning(
                "Run hooks can't call the Python function %s: %s", entry.name, result.error_message
            )


def _post_run_grace(deadline: ExecutionDeadline) -> AbstractContextManager[None]:
    """A deadline `POST_RUN_DEADLINE_GRACE_SECONDS` past the build's, when the server frees it."""

    seconds: float = deadline.deadline + POST_RUN_DEADLINE_GRACE_SECONDS - time.monotonic()
    return execution_deadline_scope(
        max_duration_seconds=max(1, math.ceil(seconds)),
        max_duration=deadline.max_duration,
        target_name=deadline.target_name,
        remediation=deadline.remediation,
    )
