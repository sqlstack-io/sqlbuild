"""Execute a project hook phase on its own connection."""

from __future__ import annotations

import logging
from collections.abc import Mapping
from contextlib import nullcontext
from typing import Any

from sqlbuild._native import (
    PlanOutput,
    PythonHookEntry,
    SqlHookEntry,
    TargetSettings,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run._helpers.execution.hooks import execute_hooks
from sqlbuild.executor.run.models import HookRelationLookup, HookRunContext
from sqlbuild.executor.run.types import HookPhase
from sqlbuild.provider.main.runtime import ProviderContainer
from sqlbuild.runtime.execution_limits.main.execution_deadlines_suspended import (
    execution_deadlines_suspended,
)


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
    """Run one phase's hooks; post_run ignores execution deadlines, so it runs after a timeout."""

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
    with execution_deadlines_suspended() if hook_phase is HookPhase.POST_RUN else nullcontext():
        connection: Any = adapter.connect(connection_config)
        try:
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
