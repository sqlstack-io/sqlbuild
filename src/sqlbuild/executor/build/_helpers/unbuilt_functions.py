"""The functions a failed model calls that its build left out and the warehouse lacks."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import (
    CompiledObjectKey,
    CompiledRelationLocation,
    CompiledResourceType,
    PlanOutput,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter

_FUNCTION_TYPES: frozenset[str] = frozenset(
    {CompiledResourceType.UDF, CompiledResourceType.TABLE_FN}
)


def missing_unbuilt_functions(
    *, plan: PlanOutput, key: CompiledObjectKey, adapter: BaseAdapter, connection: Any
) -> tuple[CompiledRelationLocation, ...]:
    """Where each excluded function `key` calls directly would be, when it isn't there."""

    built: frozenset[CompiledObjectKey] = frozenset(
        entry.key for entry in (*plan.function_entries, *plan.connection_functions)
    )
    unbuilt: list[CompiledRelationLocation] = [
        location
        for dependency in plan.upstream_deps.get(key, ())
        if dependency.resource_type in _FUNCTION_TYPES and dependency not in built
        if (location := plan.function_locations.get(dependency.name)) is not None
    ]
    return tuple(
        location
        for location in unbuilt
        if not adapter.list_functions(
            connection=connection,
            database=location.database,
            schemas=(location.schema,) if location.schema is not None else None,
            names=(location.name,),
        )
    )
