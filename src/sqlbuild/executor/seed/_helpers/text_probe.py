"""Refuse a seed whose CSV text a declared text column would silently cut or change."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import SeedPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.adapter.relations.main.resolve_qualified_name_parts import (
    resolve_qualified_name_parts,
)
from sqlbuild.adapter.type_system.main.text_retyped import text_retyped
from sqlbuild.executor.run.main._refuse_altered_text import refuse_text_cast_changes
from sqlbuild.executor.run.main._type_enforcement_relation_name import (
    resolve_type_enforcement_relation_name,
)
from sqlbuild.executor.run.models import TableTargets


def refuse_seed_text_changes(
    *,
    seed_entry: SeedPlanEntry,
    adapter: BaseAdapter,
    connection: Any,
    targets: TableTargets,
    statement_recorder: StatementRecorder,
) -> None:
    """Load the CSV's text unchanged into a probe table, then fail on any its column would alter."""

    widest: str | None = adapter.stored_bare_text_type
    if adapter.altered_text_probe_sql is None or widest is None:
        return
    probed: dict[str, str] = {
        column.name: stored
        for column in seed_entry.columns
        if text_retyped(
            target_type=(stored := adapter.render_seed_column_type(column.type)),
            delta_type=widest,
            dialect=adapter.sql_analysis_dialect_name,
        )
    }
    if not probed:
        return
    probe: str = resolve_qualified_name_parts(
        adapter=adapter,
        database=targets.target_database,
        schema=targets.target_schema,
        name=resolve_type_enforcement_relation_name(
            adapter=adapter, staging_table=targets.staging_table
        ),
    )
    adapter.load_seed(
        connection=connection,
        destination=probe,
        file_path=seed_entry.file_path,
        columns=tuple(
            ColumnInfo(name=column.name, type=widest) if column.name in probed else column
            for column in seed_entry.columns
        ),
        csv_settings=seed_entry.csv_settings,
        replace=True,
        statement_recorder=statement_recorder,
    )
    try:
        refuse_text_cast_changes(
            adapter=adapter,
            connection=connection,
            qualified=probe,
            columns=tuple(
                (ColumnInfo(name=name, type=widest), stored) for name, stored in probed.items()
            ),
        )
    finally:
        adapter.drop_table(
            connection=connection, destination=probe, statement_recorder=statement_recorder
        )
