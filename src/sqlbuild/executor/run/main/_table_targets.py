"""Public destination and staging identifier resolution for table-backed relations."""

from __future__ import annotations

from sqlbuild._native import CompiledRelationLocation
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.executor.run._helpers.execution.table_targets import (
    resolve_table_targets as _resolve_table_targets,
)
from sqlbuild.executor.run.models import TableTargets


def resolve_table_targets(
    *, adapter: BaseAdapter, destination: CompiledRelationLocation
) -> TableTargets:
    """Resolve the identifiers of a table at `destination` and of the staging table beside it."""

    return _resolve_table_targets(adapter=adapter, destination=destination)
