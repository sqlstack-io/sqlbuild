"""Shared build-aside full-refresh relation lifecycle."""

from __future__ import annotations

import contextlib
import hashlib
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.types import BuiltinAdapter, RelationType
from sqlbuild.adapter.relations.main.cached_relation_exists import cached_relation_exists
from sqlbuild.adapter.relations.main.cached_relation_type import cached_relation_type
from sqlbuild.adapter.relations.main.resolve_qualified_name_parts import (
    resolve_qualified_name_parts,
)
from sqlbuild.executor.run.models import BoundViewGuard, FullRefreshRelations
from sqlbuild.runtime.observability.classes.operation_lifecycle import (
    OperationAttributes,
    OperationLifecycle,
)
from sqlbuild.runtime.observability.main.canonicalize_operation_adapter import (
    canonicalize_operation_adapter,
)

_PREVIOUS_PREFIX: str = "__sqb_prev__"
_TABLE_RENAME_MOVES_VIEWS: frozenset[str] = frozenset(
    {BuiltinAdapter.DUCKDB, BuiltinAdapter.MOTHERDUCK}
)
_REBUILD_PREFIX: str = "__sqb_rebuild__"
_SWAP_ADAPTERS: frozenset[str] = frozenset({BuiltinAdapter.SNOWFLAKE, BuiltinAdapter.CLICKHOUSE})


def resolve_full_refresh_relations(
    *,
    adapter: BaseAdapter,
    database: str | None,
    schema: str | None,
    target_name: str,
) -> FullRefreshRelations:
    """Resolve identifier-fitted build-aside relation names."""

    identifier_limit: int = adapter.maximum_identifier_length()
    rebuild_name: str = _artifact_name(
        logical_name=target_name,
        fixed_prefix=_REBUILD_PREFIX,
        identifier_limit=identifier_limit,
    )
    previous_name: str = _artifact_name(
        logical_name=target_name,
        fixed_prefix=_PREVIOUS_PREFIX,
        identifier_limit=identifier_limit,
    )
    return FullRefreshRelations(
        target_name=target_name,
        target_qualified=_qualified(
            adapter=adapter, database=database, schema=schema, name=target_name
        ),
        database=database,
        schema=schema,
        rebuild_name=rebuild_name,
        rebuild_qualified=_qualified(
            adapter=adapter, database=database, schema=schema, name=rebuild_name
        ),
        previous_name=previous_name,
        previous_qualified=_qualified(
            adapter=adapter, database=database, schema=schema, name=previous_name
        ),
    )


def relation_exists(
    *,
    adapter: BaseAdapter,
    connection: Any,
    database: str | None,
    schema: str | None,
    name: str,
) -> bool:
    """Inspect whether one full-refresh relation exists."""

    return cached_relation_exists(
        adapter=adapter, connection=connection, database=database, schema=schema, name=name
    )


def promote_full_refresh_rebuild(
    *,
    adapter: BaseAdapter,
    connection: Any,
    relations: FullRefreshRelations,
    target_exists: bool,
    statement_recorder: StatementRecorder,
    bound_views: BoundViewGuard | None = None,
) -> None:
    """Promote a rebuild; dropping prev at the next swap is retention pruning only."""

    guard: BoundViewGuard = bound_views or BoundViewGuard()

    with OperationLifecycle(
        operation_kind="warehouse",
        operation_name="relation_promotion",
        attributes=OperationAttributes(
            phase="promote",
            strategy="build_aside",
            adapter=canonicalize_operation_adapter(adapter.adapter_name),
            target_kind="relation",
        ),
    ) as lifecycle:
        with guard.transaction():
            if target_exists:
                adapter.drop(
                    connection=connection,
                    destination=relations.previous_qualified,
                    if_exists=True,
                    statement_recorder=statement_recorder,
                )
            if (
                target_exists
                and adapter.adapter_name in _TABLE_RENAME_MOVES_VIEWS
                and _live_view(adapter=adapter, connection=connection, relations=relations)
            ):
                _replace_live_view(
                    adapter=adapter,
                    connection=connection,
                    relations=relations,
                    statement_recorder=statement_recorder,
                )
            elif target_exists and adapter.adapter_name in _SWAP_ADAPTERS:
                _swap_through_previous(
                    adapter=adapter,
                    connection=connection,
                    relations=relations,
                    statement_recorder=statement_recorder,
                )
            else:
                promote_staged_relation(
                    adapter=adapter,
                    connection=connection,
                    target_qualified=relations.target_qualified,
                    staged_qualified=relations.rebuild_qualified,
                    displaced_qualified=relations.previous_qualified,
                    target_exists=target_exists,
                    statement_recorder=statement_recorder,
                )
            _ = guard.rebind()
        lifecycle.completed(metadata={"changed_count": 1})


def _live_view(*, adapter: BaseAdapter, connection: Any, relations: FullRefreshRelations) -> bool:
    """Whether the live relation is a view, which table renames must not move aside."""

    return (
        cached_relation_type(
            adapter=adapter,
            connection=connection,
            database=relations.database,
            schema=relations.schema,
            name=relations.target_name,
        )
        == RelationType.VIEW
    )


def _replace_live_view(
    *,
    adapter: BaseAdapter,
    connection: Any,
    relations: FullRefreshRelations,
    statement_recorder: StatementRecorder,
) -> None:
    """Drop a live view the rebuild replaces; a view keeps no data to retain as prev."""

    adapter.drop_view(
        connection=connection,
        destination=relations.target_qualified,
        if_exists=True,
        statement_recorder=statement_recorder,
    )
    adapter.rename(
        connection=connection,
        origin=relations.rebuild_qualified,
        destination=relations.target_qualified,
        statement_recorder=statement_recorder,
    )


def _swap_through_previous(
    *,
    adapter: BaseAdapter,
    connection: Any,
    relations: FullRefreshRelations,
    statement_recorder: StatementRecorder,
) -> None:
    """Name the rebuild as prev, then swap it live, so the old generation never sits under the
    rebuild name, which the next full refresh drops as a leftover. A refused swap names the
    rebuild back where it can, so the failure reports where it is kept; the swap's error is the
    one raised."""

    adapter.rename(
        connection=connection,
        origin=relations.rebuild_qualified,
        destination=relations.previous_qualified,
        statement_recorder=statement_recorder,
    )
    try:
        adapter.swap(
            connection=connection,
            left=relations.target_qualified,
            right=relations.previous_qualified,
            statement_recorder=statement_recorder,
        )
    except Exception:
        with contextlib.suppress(Exception):
            adapter.rename(
                connection=connection,
                origin=relations.previous_qualified,
                destination=relations.rebuild_qualified,
                statement_recorder=statement_recorder,
            )
        raise


def promote_staged_relation(
    *,
    adapter: BaseAdapter,
    connection: Any,
    target_qualified: str,
    staged_qualified: str,
    displaced_qualified: str,
    target_exists: bool,
    statement_recorder: StatementRecorder,
) -> None:
    """Promote a staged relation without dropping anything; a live target moves aside."""

    if not target_exists:
        adapter.rename(
            connection=connection,
            origin=staged_qualified,
            destination=target_qualified,
            statement_recorder=statement_recorder,
        )
        return
    if adapter.adapter_name in _SWAP_ADAPTERS:
        adapter.swap(
            connection=connection,
            left=target_qualified,
            right=staged_qualified,
            statement_recorder=statement_recorder,
        )
        adapter.rename(
            connection=connection,
            origin=staged_qualified,
            destination=displaced_qualified,
            statement_recorder=statement_recorder,
        )
        return
    adapter.rename(
        connection=connection,
        origin=target_qualified,
        destination=displaced_qualified,
        statement_recorder=statement_recorder,
    )
    adapter.rename(
        connection=connection,
        origin=staged_qualified,
        destination=target_qualified,
        statement_recorder=statement_recorder,
    )


def _artifact_name(*, logical_name: str, fixed_prefix: str, identifier_limit: int) -> str:
    available: int = identifier_limit - len(fixed_prefix)
    if len(logical_name) <= available:
        return fixed_prefix + logical_name
    digest: str = hashlib.sha256(logical_name.encode()).hexdigest()[:12]
    fitted: str = logical_name[: max(1, available - len(digest) - 1)]
    return f"{fixed_prefix}{fitted}_{digest}"


def _qualified(*, adapter: BaseAdapter, database: str | None, schema: str | None, name: str) -> str:
    return resolve_qualified_name_parts(
        adapter=adapter, database=database, schema=schema, name=name
    )
