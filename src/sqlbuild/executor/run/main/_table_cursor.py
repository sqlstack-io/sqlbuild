"""Public runtime cursor resolution for table models."""

from __future__ import annotations

from sqlbuild.executor.run._helpers.execution.table_targets import resolve_table_targets
from sqlbuild.executor.run._helpers.materializations.table_cursor import (
    resolve_table_cursor as _resolve_table_cursor,
)
from sqlbuild.executor.run.models import ModelMaterializationContext, TableCursorResolution


def resolve_table_cursor(*, context: ModelMaterializationContext) -> TableCursorResolution:
    """The entry's SQL bound to the cursor window its inputs give, as a build of it resolves it."""

    return _resolve_table_cursor(
        context=context,
        targets=resolve_table_targets(
            adapter=context.adapter, destination=context.entry.destination
        ),
        is_full_refresh=False,
    )
