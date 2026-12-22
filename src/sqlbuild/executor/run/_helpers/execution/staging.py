"""Staging relation creation for staged table promotion."""

from __future__ import annotations

from typing import Any

from dagnet.diagnostics.main.diagnostics_context import diagnostics_context
from dagnet.runtime.observability.main.canonicalize_operation_adapter import (
    canonicalize_operation_adapter,
)
from dagnet.runtime.observability.models import OperationAttributes

from sqlbuild._native import Fingerprint, ModelPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.executor.run._helpers.execution.results import build_failed_result
from sqlbuild.executor.run._helpers.execution.table_config import model_table_config
from sqlbuild.executor.run._helpers.materializations.comments import (
    write_model_comments,
    write_promoted_model_comments,
)
from sqlbuild.executor.run._helpers.validation.declared_nullability import (
    apply_declared_nullability,
)
from sqlbuild.executor.run._helpers.validation.type_enforcement import (
    enforce_types_staged,
    stored_declared_columns,
)
from sqlbuild.executor.run.models import (
    ModelExecutionResult,
    ModelMaterializationContext,
    TableLifecycleState,
    TableTargets,
)
from sqlbuild.executor.run.types import ExecutionPhase
from sqlbuild.runtime.observability.classes.operation_lifecycle import (
    OperationLifecycle,
)


def create_staging_relation(
    *,
    context: ModelMaterializationContext,
    staging_qualified: str,
    resolved_sql: str,
    statement_recorder: StatementRecorder,
) -> Fingerprint | None:
    """Create the staging relation via CTAS."""

    adapter: BaseAdapter = context.adapter
    connection: Any = context.connection
    with OperationLifecycle(
        operation_kind="warehouse",
        operation_name="staging_creation",
        attributes=OperationAttributes(
            phase="create",
            adapter=canonicalize_operation_adapter(adapter.adapter_name),
            target_kind="staging_relation",
        ),
    ) as lifecycle:
        create_intermediate_table(
            adapter=adapter,
            connection=connection,
            destination=staging_qualified,
            sql=resolved_sql,
            config=model_table_config(context.entry),
            statement_recorder=statement_recorder,
        )
        lifecycle.completed(metadata={"changed_count": 1})
    return None


def create_intermediate_table(
    *,
    adapter: BaseAdapter,
    connection: Any,
    destination: str,
    sql: str,
    config: dict[str, Any] | None,
    statement_recorder: StatementRecorder,
) -> None:
    """Create a table only SQLBuild writes, replacing one an interrupted run left behind."""

    if not adapter.create_table_as_replaces():
        adapter.drop_table(
            connection=connection, destination=destination, statement_recorder=statement_recorder
        )
    adapter.create_table_as(
        connection=connection,
        destination=destination,
        sql=sql,
        config=config,
        statement_recorder=statement_recorder,
    )


def finish_staging(
    *,
    context: ModelMaterializationContext,
    targets: TableTargets,
    state: TableLifecycleState,
    declared_columns: tuple[ColumnInfo, ...],
) -> ModelExecutionResult | None:
    """Give the staging relation its declared types and comments, or the failure that stops it."""

    entry: ModelPlanEntry = context.entry
    phase: ExecutionPhase = ExecutionPhase.TYPE_ENFORCEMENT
    try:
        if entry.type_enforcement and declared_columns:
            with diagnostics_context(
                sqlbuild_phase="type_enforcement", sqlbuild_action_name="rebuild_staging"
            ):
                enforce_types_staged(
                    adapter=context.adapter,
                    connection=context.connection,
                    staging_qualified=targets.staging_qualified,
                    staging_database=targets.target_database,
                    staging_schema=targets.target_schema,
                    staging_table=targets.staging_table,
                    declared_columns=stored_declared_columns(
                        adapter=context.adapter, declared_columns=declared_columns
                    ),
                    table_config={
                        "table_type": entry.table_type,
                        "physical_storage": entry.physical_storage,
                        "change_tracking": bool(entry.dynamic_readers),
                    },
                    statement_recorder=state.statement_recorder,
                )
        apply_declared_nullability(
            adapter=context.adapter,
            connection=context.connection,
            entry=entry,
            qualified=targets.staging_qualified,
            statement_recorder=state.statement_recorder,
        )
        phase = ExecutionPhase.STAGING
        write_model_comments(
            context=context,
            name=targets.staging_table,
            is_view=False,
            created=True,
            statement_recorder=state.statement_recorder,
        )
    except Exception as exc:
        return build_failed_result(
            entry=entry,
            phase=phase,
            error=exc,
            staging_relation=targets.staging_qualified,
            warnings=state.warnings,
            audit_results=state.audit_results,
            statement_recorder=state.statement_recorder,
        )
    return None


def promoted_comments_failure(
    *, context: ModelMaterializationContext, targets: TableTargets, state: TableLifecycleState
) -> ModelExecutionResult | None:
    """Comment the promoted table again where promotion kept its comments, or the failure."""

    try:
        write_promoted_model_comments(
            context=context, name=targets.target_table, statement_recorder=state.statement_recorder
        )
    except Exception as exc:
        return build_failed_result(
            entry=context.entry,
            phase=ExecutionPhase.PROMOTION,
            error=exc,
            promoted_relation=targets.target_qualified,
            warnings=state.warnings,
            audit_results=state.audit_results,
            statement_recorder=state.statement_recorder,
            hook_results=state.hook_results,
        )
    return None
