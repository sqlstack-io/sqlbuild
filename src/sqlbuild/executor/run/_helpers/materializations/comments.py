"""Write a built model's description to its relation as table and column comments."""

from __future__ import annotations

from dagnet.diagnostics.main.diagnostics_context import diagnostics_context

from sqlbuild._native import ModelPlanEntry
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.main.is_quoted_identifier import is_quoted_identifier
from sqlbuild.adapter.contract.models import RelationComments
from sqlbuild.adapter.contract.types import PromotionStrategy
from sqlbuild.adapter.relations.main.cached_relation_columns import cached_relation_columns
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
    """Compile's output columns if they list every described column, unless clearing or the adapter
    reads stored names; otherwise the relation's own."""

    entry: ModelPlanEntry = context.entry
    if not entry.column_comments and not entry.comments_changed:
        return (), False
    if (
        entry.expected_output_columns is not None
        and not entry.comments_changed
        and not context.adapter.comment_columns_read_from_catalog
        and _lists_every_described(entry.expected_output_columns, entry.column_comments)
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


def _lists_every_described(
    columns: tuple[str, ...], comments: tuple[tuple[str, str | None], ...]
) -> bool:
    """Whether `columns` holds every described column, matched as the comments will be."""

    matched: tuple[tuple[str, str | None], ...] = matched_column_comments(
        comments=comments, columns=columns, live=False, clears=False
    )
    listed: set[str] = {name[1:-1] if is_quoted_identifier(name) else name for name, _ in matched}
    return all(name in listed for name, text in comments if text is not None)
