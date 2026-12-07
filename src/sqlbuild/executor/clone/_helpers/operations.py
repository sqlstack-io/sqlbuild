"""Clone execution operations."""

from __future__ import annotations

from typing import Any

from sqlbuild._native import CloneSourcePlanEntry, ModelPlanEntry, SeedPlanEntry
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import RelationInfo, RelationLookup
from sqlbuild.adapter.contract.types import RelationType
from sqlbuild.adapter.relations.main.resolve_relation_location_qualified_name import (
    resolve_relation_location_qualified_name,
)
from sqlbuild.adapter.type_system.main.normalize_relation_type import normalize_relation_type
from sqlbuild.executor.build.constants import BUILD_CLONE_KIND_MISMATCH_CODE
from sqlbuild.executor.clone.main._clone_relation_operation import clone_relation_by_names
from sqlbuild.executor.clone.main._recreate_view_operation import recreate_view_by_names
from sqlbuild.executor.clone.models import CloneItemResult
from sqlbuild.executor.scheduling.main._failed_result import failed_result


def clone_relation(
    *,
    destination_entry: CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry,
    origin_entry: CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry,
    adapter: BaseAdapter,
    destination_connection: Any,
    hard_copy: bool,
    origin_lookup: RelationLookup,
    destination_is_transient: bool = False,
) -> CloneItemResult:
    origin: RelationInfo | None = origin_lookup.get(
        database=origin_entry.destination.database,
        schema=origin_entry.destination.schema,
        name=origin_entry.destination.name,
    )
    if (
        origin is not None
        and not hard_copy
        and adapter.supports_zero_copy_clone()
        and not isinstance(origin_entry, CloneSourcePlanEntry)
        and normalize_relation_type(origin.relation_type) == RelationType.VIEW
    ):
        origin_relation: str = qualified_name(adapter=adapter, entry=origin_entry)
        return failed_result(
            CloneItemResult,
            name=destination_entry.name,
            code=BUILD_CLONE_KIND_MISMATCH_CODE,
            reason=(
                f"{origin_relation} is a view in the origin target, but the project builds "
                f"{destination_entry.name} as a table; build it in the origin target first"
            ),
            origin_relation=origin_relation,
            destination_relation=qualified_name(adapter=adapter, entry=destination_entry),
        )
    clone_as_transient: bool = destination_is_transient or origin_lookup.is_transient(
        database=origin_entry.destination.database,
        schema=origin_entry.destination.schema,
        name=origin_entry.destination.name,
    )
    return clone_relation_by_names(
        name=destination_entry.name,
        origin_relation=qualified_name(adapter=adapter, entry=origin_entry),
        destination_relation=qualified_name(adapter=adapter, entry=destination_entry),
        origin_exists=origin_lookup.exists(
            database=origin_entry.destination.database,
            schema=origin_entry.destination.schema,
            name=origin_entry.destination.name,
        ),
        adapter=adapter,
        connection=destination_connection,
        hard_copy=hard_copy,
        origin_is_transient=clone_as_transient,
    )


def recreate_view(
    *,
    destination_entry: ModelPlanEntry,
    origin_entry: SeedPlanEntry | ModelPlanEntry,
    adapter: BaseAdapter,
    destination_connection: Any,
) -> CloneItemResult:
    return recreate_view_by_names(
        name=destination_entry.name,
        origin_relation=qualified_name(adapter=adapter, entry=origin_entry),
        destination_relation=qualified_name(adapter=adapter, entry=destination_entry),
        view_sql=destination_entry.resolved_sql,
        adapter=adapter,
        connection=destination_connection,
    )


def qualified_name(
    *, adapter: BaseAdapter, entry: CloneSourcePlanEntry | SeedPlanEntry | ModelPlanEntry
) -> str:
    return resolve_relation_location_qualified_name(adapter=adapter, location=entry.destination)
