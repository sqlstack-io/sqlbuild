"""Public promotion of a table built in the staging relation beside it."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.executor.run._helpers.execution.promotion import promote_relation_to_destination
from sqlbuild.executor.run.models import TableTargets


def promote_table(
    *,
    adapter: BaseAdapter,
    connection: Any,
    targets: TableTargets,
    statement_recorder: StatementRecorder,
) -> None:
    """Replace the table `targets` names with its staging table."""

    _ = promote_relation_to_destination(
        adapter=adapter,
        connection=connection,
        origin_relation=targets.staging_qualified,
        destination_relation=targets.target_qualified,
        destination_database=targets.target_database,
        destination_schema=targets.target_schema,
        destination_name=targets.target_table,
        statement_recorder=statement_recorder,
    )
