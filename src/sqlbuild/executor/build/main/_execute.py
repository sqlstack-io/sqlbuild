"""Build execution orchestration over a planned execution schedule."""

from __future__ import annotations

import logging
from contextlib import AbstractContextManager, nullcontext
from dataclasses import replace
from typing import Any

from sqlbuild._native import PlanOutput, RetentionPlanPhase, SourceEntry, aggregate_build_result
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapter.relations.main.relation_metadata_cache_scope import (
    relation_metadata_cache_scope,
)
from sqlbuild.compiler.auditing.types import AuditOutcome
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.auditing.main._project_results import (
    AuditResultProjection,
    project_audit_result_batch,
)
from sqlbuild.executor.auditing.main.audit_result_publication_scope import (
    audit_result_publication_scope,
)
from sqlbuild.executor.auditing.models import AuditExecutionResult
from sqlbuild.executor.build._helpers.node_errors import stops_build
from sqlbuild.executor.build._helpers.retention import (
    apply_retention_phase,
    reconcile_retention_after_build,
)
from sqlbuild.executor.build.classes.build_scheduler import BuildScheduler
from sqlbuild.executor.build.constants import (
    BUILD_FINGERPRINTS_UNRECORDED_CODE,
    BUILD_RETENTION_UNRECONCILED_CODE,
)
from sqlbuild.executor.build.models import (
    BuildCallbacks,
    BuildCustomizations,
    BuildExecutionResult,
    BuildInitialState,
    BuildRuntimeParams,
    FunctionExecutionResult,
    SeedExecutionResult,
)
from sqlbuild.executor.build.types import BuildStatus
from sqlbuild.executor.dynamic_pauses.classes.dynamic_hold import DynamicHold
from sqlbuild.executor.dynamic_pauses.main.hold_dynamic_models import (
    hold_dynamic_models,
)
from sqlbuild.executor.load.main._cursor_window import refuse_unusable_windows
from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.migrations.main._apply import apply_model_migrations
from sqlbuild.executor.migrations.main._apply_columns import apply_column_migrations
from sqlbuild.executor.run.main._held_fingerprints import write_held_fingerprints
from sqlbuild.executor.run.models import ModelExecutionResult
from sqlbuild.executor.testing.models import SqlTestExecutionResult


def execute_build_plan(
    *,
    plan: PlanOutput,
    adapter: BaseAdapter,
    connection_config: dict[str, object],
    connections: tuple[Any, ...],
    scheduler_connection: Any,
    runtime: BuildRuntimeParams,
    callbacks: BuildCallbacks | None = None,
    customizations: BuildCustomizations | None = None,
    initial_state: BuildInitialState | None = None,
    schema_prepared: bool = False,
) -> BuildExecutionResult:
    """Execute a build plan with the DAG scheduler, holding the dynamic models it touches."""

    loaded_sources: list[SourceEntry] = [
        plan.source_map[entry.key.name] for entry in plan.source_load_entries
    ]
    _ = refuse_unusable_windows(
        loaders=(
            (source.loader, source.cursor_column, source)
            for source in loaded_sources
            if source.loader is not None
        ),
        window=(
            runtime.start_cursor_ts,
            runtime.end_cursor_ts,
            runtime.start_cursor_int,
            runtime.end_cursor_int,
        ),
        dialect=adapter.adapter_name,
    )
    hold: DynamicHold | None = hold_dynamic_models(
        plan=plan, adapter=adapter, runtime=runtime, connection_config=connection_config
    )
    resolved_callbacks: BuildCallbacks = callbacks if callbacks is not None else BuildCallbacks()
    scheduler: BuildScheduler = BuildScheduler(
        plan=plan,
        adapter=adapter,
        connection_config=connection_config,
        connections=connections,
        scheduler_connection=scheduler_connection,
        runtime=replace(runtime, dynamic_hold=hold),
        callbacks=resolved_callbacks,
        customizations=customizations if customizations is not None else BuildCustomizations(),
        initial_state=initial_state if initial_state is not None else BuildInitialState(),
        schema_prepared=schema_prepared,
    )
    # The hold resumes on the scheduler connection as it is then, replaced if it stopped
    # responding, so the replacement is closed only once the hold has let go.
    held: AbstractContextManager[object] = (
        nullcontext()
        if hold is None
        else hold.holding(
            connection=scheduler.post_build_connection,
            on_progress=resolved_callbacks.on_lifecycle_progress,
        )
    )
    try:
        with relation_metadata_cache_scope(adapter=adapter), held:
            return _execute_build_plan(
                plan=plan,
                adapter=adapter,
                scheduler=scheduler,
                scheduler_connection=scheduler_connection,
                runtime=runtime,
                callbacks=resolved_callbacks,
            )
    finally:
        scheduler.close()


def _execute_build_plan(
    *,
    plan: PlanOutput,
    adapter: BaseAdapter,
    scheduler: BuildScheduler,
    scheduler_connection: Any,
    runtime: BuildRuntimeParams,
    callbacks: BuildCallbacks,
) -> BuildExecutionResult:
    _ = apply_model_migrations(
        plan=plan,
        adapter=adapter,
        connection=scheduler_connection,
        run_id=runtime.run_id,
        on_progress=callbacks.on_lifecycle_progress,
    )
    _ = apply_column_migrations(
        plan=plan,
        adapter=adapter,
        connection=scheduler_connection,
        run_id=runtime.run_id,
        on_progress=callbacks.on_lifecycle_progress,
    )
    _ = apply_retention_phase(
        plan=plan,
        adapter=adapter,
        connection=scheduler_connection,
        phase=RetentionPlanPhase.PRE,
    )

    model_results: tuple[ModelExecutionResult, ...]
    seed_results: tuple[SeedExecutionResult, ...]
    function_results: tuple[FunctionExecutionResult, ...]
    load_results: tuple[LoadExecutionResult, ...]
    test_results: tuple[SqlTestExecutionResult, ...]
    source_audit_results: tuple[AuditExecutionResult, ...]
    end_audit_results: tuple[AuditExecutionResult, ...]
    storage_database, storage_schema = runtime.own_tables_location or (None, None)
    with audit_result_publication_scope(
        plan=plan, storage_database=storage_database, storage_schema=storage_schema
    ):
        try:
            (
                model_results,
                seed_results,
                function_results,
                load_results,
                test_results,
                source_audit_results,
                end_audit_results,
            ) = scheduler.run()
        finally:
            unrecorded: tuple[int, str] | None = write_held_fingerprints(
                fingerprint_writes=scheduler.fingerprint_writes,
                adapter=adapter,
                connection=scheduler.post_build_connection(),
            )
            if unrecorded is not None:
                logging.getLogger(__name__).warning(
                    "%s The fingerprints of %d %s rebuilt unchanged were not recorded: %s",
                    BUILD_FINGERPRINTS_UNRECORDED_CODE,
                    unrecorded[0],
                    "model" if unrecorded[0] == 1 else "models",
                    unrecorded[1],
                )
        all_audit_results: tuple[AuditExecutionResult, ...] = _all_audit_results(
            model_results=model_results,
            source_audit_results=source_audit_results,
            end_audit_results=end_audit_results,
        )
        projection: AuditResultProjection = project_audit_result_batch(
            plan=plan,
            results=all_audit_results,
            adapter=adapter,
            connection=scheduler.post_build_connection(),
            storage_database=storage_database,
            storage_schema=storage_schema,
        )

    result: BuildExecutionResult = aggregate_build_result(
        model_results=model_results,
        seed_results=seed_results,
        function_results=function_results,
        load_results=load_results,
        test_results=test_results,
        source_audit_results=source_audit_results,
        end_audit_results=end_audit_results,
    )
    result = replace(
        result,
        audit_result_projection_attempted_count=projection.attempted_count,
        audit_result_projection_written_count=projection.written_count,
        audit_result_projection_failed_count=projection.failed_count,
    )
    if unrecorded is not None:
        result = replace(
            result,
            unrecorded_fingerprint_count=unrecorded[0],
            unrecorded_fingerprint_error=unrecorded[1],
        )
    if result.status == BuildStatus.SUCCESS:
        unreconciled: str | None = _reconcile_retention(
            plan=plan, adapter=adapter, scheduler=scheduler
        )
        if unreconciled is not None:
            result = replace(result, unreconciled_retention_error=unreconciled)
    return result


def _reconcile_retention(
    *, plan: PlanOutput, adapter: BaseAdapter, scheduler: BuildScheduler
) -> str | None:
    """Converge retention after a successful build; why it could not, which only warns.

    The nodes' work is done, so a warehouse failure here never fails the build: it is retried once
    on the scheduler connection probed again, replaced if it stopped responding. A refusal of the
    project's retention settings still fails it, as it does before the nodes run.
    """

    failure: Exception | None = None
    after_error: bool
    for after_error in (False, True):
        try:
            reconcile_retention_after_build(
                plan=plan,
                adapter=adapter,
                connection=scheduler.post_build_connection(after_error=after_error),
            )
        except Exception as error:
            # A refusal of the project's own settings fails the same way every time.
            if stops_build(error) or isinstance(error, (AdapterUserError, ExecutorInputError)):
                raise
            failure = error
            continue
        return None
    message: str = str(failure).strip() or type(failure).__name__
    logging.getLogger(__name__).warning(
        "%s Retention was not converged after the build: %s",
        BUILD_RETENTION_UNRECONCILED_CODE,
        message,
    )
    return message


def _all_audit_results(
    *,
    model_results: tuple[ModelExecutionResult, ...],
    source_audit_results: tuple[AuditExecutionResult, ...],
    end_audit_results: tuple[AuditExecutionResult, ...],
) -> tuple[AuditExecutionResult, ...]:
    results: list[AuditExecutionResult] = [*source_audit_results, *end_audit_results]
    for model_result in model_results:
        results.extend(model_result.audit_results)
    return tuple(result for result in results if result.outcome != AuditOutcome.SKIPPED)
