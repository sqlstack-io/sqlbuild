"""Write a built model's description to its relation as table and column comments."""

from __future__ import annotations

from sqlbuild._native import ModelPlanEntry
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationComments
from sqlbuild.adapter.contract.types import PromotionStrategy
from sqlbuild.adapter.relations.main.cached_relation_columns import cached_relation_columns
from sqlbuild.diagnostics.main.diagnostics_context import diagnostics_context
from sqlbuild.executor.run.main._matched_column_comments import matched_column_comments
from sqlbuild.executor.run.models import ModelMaterializationContext


def write_model_comments(
    *,
    context: ModelMaterializationContext,
    name: str,
    is_view: bool,
    created: bool,
    statement_recorder: StatementRecorder,
) -> None:
    """Comment relation `name` beside the destination when created or its comments changed."""

    entry: ModelPlanEntry = context.entry
    if not (created or entry.comments_changed):
        return
    if not context.adapter.supports_warehouse_comments():
        return
    with diagnostics_context(sqlbuild_phase="comments", sqlbuild_action_name="write"):
        columns, live = _relation_columns(context=context, name=name)
        context.adapter.write_relation_comments(
            connection=context.connection,
            database=entry.destination.database,
            schema=entry.destination.schema,
            name=name,
            comments=RelationComments(
                is_view=is_view,
                table=entry.table_comment,
                columns=matched_column_comments(
                    comments=entry.column_comments,
                    columns=columns,
                    live=live,
                    clears=entry.comments_changed,
                ),
                clears=entry.comments_changed,
            ),
            statement_recorder=statement_recorder,
        )


def write_promoted_model_comments(
    *, context: ModelMaterializationContext, name: str, statement_recorder: StatementRecorder
) -> None:
    """Comment table `name` again when promotion replaced into it, which keeps its own comments."""

    if context.adapter.default_promotion_strategy() != PromotionStrategy.ATOMIC_REPLACE:
        return
    write_model_comments(
        context=context,
        name=name,
        is_view=False,
        created=False,
        statement_recorder=statement_recorder,
    )


def _relation_columns(
    *, context: ModelMaterializationContext, name: str
) -> tuple[tuple[str, ...], bool]:
    """Compile's output columns if known, unless clearing or the adapter reads stored names."""

    entry: ModelPlanEntry = context.entry
    if not entry.column_comments and not entry.comments_changed:
        return (), False
    if (
        entry.expected_output_columns is not None
        and not entry.comments_changed
        and not context.adapter.comment_columns_read_from_catalog
    ):
        return entry.expected_output_columns, False
    return tuple(
        column.name
        for column in cached_relation_columns(
            adapter=context.adapter,
            connection=context.connection,
            database=entry.destination.database,
            schema=entry.destination.schema,
            name=name,
        )
    ), True
