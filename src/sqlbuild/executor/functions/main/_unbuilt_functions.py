"""Why a failed model failed, when it calls functions its build left out and the warehouse lacks."""

from __future__ import annotations

from itertools import chain
from typing import Any

from sqlbuild._native import (
    FUNCTIONS_NOT_BUILT_KEY,
    CompiledObjectKey,
    CompiledRelationLocation,
    PlanOutput,
)
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import FunctionInfo
from sqlbuild.executor.functions.constants import FUNCTION_RESOURCE_TYPES


def unbuilt_functions_reason(
    *, plan: PlanOutput, key: CompiledObjectKey, adapter: BaseAdapter, connection: Any
) -> str | None:
    """One clause per left-out function `key` calls directly that isn't there, or None."""

    built: frozenset[CompiledObjectKey] = frozenset(
        entry.key for entry in (*plan.function_entries, *plan.connection_functions)
    )
    unbuilt: tuple[CompiledRelationLocation, ...] = tuple(
        location
        for dependency in plan.upstream_deps.get(key, ())
        if dependency.resource_type in FUNCTION_RESOURCE_TYPES and dependency not in built
        if (location := plan.function_locations.get(dependency.name)) is not None
    )
    if not unbuilt:
        return None
    left_out: object = plan.metadata.get(FUNCTIONS_NOT_BUILT_KEY)
    switched_off: frozenset[tuple[str | None, str | None, str]] = frozenset(
        (location.database, location.schema, location.name)
        for name in (left_out if isinstance(left_out, list | tuple) else ())
        if isinstance(name, str)
        if (location := plan.function_locations.get(name)) is not None
    )
    databases: set[str | None] = {location.database for location in unbuilt}
    present: frozenset[tuple[str | None, str]] = frozenset(
        chain.from_iterable(
            _listed_functions(
                adapter=adapter, connection=connection, unbuilt=unbuilt, database=database
            )
            for database in databases
        )
    )
    clauses: list[str] = []
    location: CompiledRelationLocation
    for location in unbuilt:
        if (location.database, location.name.casefold()) in present:
            continue
        parts: list[str] = [part for part in (location.database, location.schema) if part]
        remedy: str = (
            "build_functions = false, so run the job that builds functions"
            if (location.database, location.schema, location.name) in switched_off
            else "this build excludes it, so build it first"
        )
        clauses.append(f"function {location.name} doesn't exist in {'.'.join(parts)}; {remedy}")
    return "; ".join(clauses) or None


def _listed_functions(
    *,
    adapter: BaseAdapter,
    connection: Any,
    unbuilt: tuple[CompiledRelationLocation, ...],
    database: str | None,
) -> frozenset[tuple[str | None, str]]:
    """The unbuilt functions in `database` the warehouse lists, in one lookup."""

    here: tuple[CompiledRelationLocation, ...] = tuple(
        location for location in unbuilt if location.database == database
    )
    schemas: tuple[str, ...] = tuple(
        sorted({location.schema for location in here if location.schema is not None})
    )
    listed: tuple[FunctionInfo, ...] = adapter.list_functions(
        connection=connection,
        database=database,
        schemas=schemas or None,
        names=tuple(sorted({location.name for location in here})),
    )
    return frozenset((database, info.name.casefold()) for info in listed)
