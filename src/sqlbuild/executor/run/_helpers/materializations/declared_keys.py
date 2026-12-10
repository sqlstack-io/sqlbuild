"""Give a built model's table the primary and foreign keys its header declares."""

from __future__ import annotations

from sqlbuild._native import IncrementalMode, MaterializationType, ModelPlanEntry
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import DeclaredTableKeys, ForeignKeyConstraint
from sqlbuild.diagnostics.main.diagnostics_context import diagnostics_context
from sqlbuild.executor.run.models import ModelMaterializationContext

_UPSERTING_STRATEGIES: frozenset[str] = frozenset({"merge", "delete_insert"})


def apply_model_declared_keys(
    *,
    context: ModelMaterializationContext,
    relation: str,
    audited_before_visible: bool,
    statement_recorder: StatementRecorder,
) -> tuple[str, ...]:
    """Key `relation`, trusted if audited before it shows; warnings for keys refused."""

    entry: ModelPlanEntry = context.entry
    incremental: bool = entry.materialization_type is MaterializationType.INCREMENTAL
    declared: bool = bool(entry.declared_primary_key or entry.declared_foreign_keys)
    if not (declared or incremental) or not context.adapter.supports_declared_keys():
        return ()
    keys: DeclaredTableKeys = DeclaredTableKeys(
        primary=entry.declared_primary_key,
        foreign=tuple(
            ForeignKeyConstraint(columns=columns, relation=target, fields=fields)
            for columns, target, fields in entry.declared_foreign_keys
        ),
        rely=_upserts_by_primary_key(entry) if incremental else audited_before_visible,
    )
    with diagnostics_context(sqlbuild_phase="declared_keys", sqlbuild_action_name="apply"):
        refusals: tuple[str, ...] = context.adapter.apply_declared_keys(
            connection=context.connection,
            destination=relation,
            keys=keys,
            statement_recorder=statement_recorder,
        )
    return tuple(f"{entry.name}: {refusal}" for refusal in refusals)


def _upserts_by_primary_key(entry: ModelPlanEntry) -> bool:
    """Whether every write replaces rows by the declared primary key, so it stays unique."""

    key: tuple[str, ...] = entry.replace_key or entry.unique_key
    return (
        bool(entry.declared_primary_key)
        and entry.incremental_mode is not IncrementalMode.MICROBATCH
        and entry.incremental_strategy in _UPSERTING_STRATEGIES
        and {column.casefold() for column in key}
        == {column.casefold() for column in entry.declared_primary_key}
    )


def withdraw_model_declared_keys(
    *,
    context: ModelMaterializationContext,
    relation: str | None,
    statement_recorder: StatementRecorder,
) -> tuple[str, ...]:
    """Unkey a changed table that failed its audits (None: none changed); warnings for refusals."""

    if relation is None or not context.adapter.supports_declared_keys():
        return ()
    with diagnostics_context(sqlbuild_phase="declared_keys", sqlbuild_action_name="withdraw"):
        refusals: tuple[str, ...] = context.adapter.apply_declared_keys(
            connection=context.connection,
            destination=relation,
            keys=DeclaredTableKeys(primary=(), foreign=(), rely=False),
            statement_recorder=statement_recorder,
        )
    return tuple(f"{context.entry.name}: {refusal}" for refusal in refusals)
