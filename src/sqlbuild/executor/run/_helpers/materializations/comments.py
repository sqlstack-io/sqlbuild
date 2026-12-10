"""Write a built model's description to its relation as table and column comments."""

from __future__ import annotations

from sqlbuild._native import ModelPlanEntry
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationComments
from sqlbuild.diagnostics.main.diagnostics_context import diagnostics_context
from sqlbuild.executor.run.models import ModelMaterializationContext


def write_model_comments(
    *,
    context: ModelMaterializationContext,
    relation: str,
    is_view: bool,
    created: bool,
    statement_recorder: StatementRecorder,
) -> None:
    """Comment `relation` when created or its comments changed; a kept one clears other columns."""

    entry: ModelPlanEntry = context.entry
    if not (created or entry.comments_changed):
        return
    if not context.adapter.supports_warehouse_comments():
        return
    columns: tuple[tuple[str, str | None], ...] = entry.column_comments
    with diagnostics_context(sqlbuild_phase="comments", sqlbuild_action_name="write"):
        if not created:
            described: frozenset[str] = frozenset(name for name, _ in columns)
            columns += tuple(
                (column.name, None)
                for column in context.adapter.get_columns(
                    connection=context.connection,
                    database=entry.destination.database,
                    schema=entry.destination.schema,
                    name=entry.destination.name,
                )
                if column.name not in described
            )
        context.adapter.write_relation_comments(
            connection=context.connection,
            destination=relation,
            comments=RelationComments(
                is_view=is_view,
                table=entry.table_comment,
                columns=columns,
                clears=not created,
            ),
            statement_recorder=statement_recorder,
        )
