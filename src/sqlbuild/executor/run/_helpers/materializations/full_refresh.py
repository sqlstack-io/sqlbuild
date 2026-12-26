"""Shared build-aside full-refresh relation lifecycle."""

from __future__ import annotations

import contextlib
import hashlib
from typing import Any

from dagnet.runtime.observability.main.canonicalize_operation_adapter import (
    canonicalize_operation_adapter,
)
from dagnet.runtime.observability.models import OperationAttributes

from sqlbuild._native import PREVIOUS_RELATION_PREFIX, REBUILD_RELATION_PREFIX
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.constants import (
    MIN_QUOTED_IDENTIFIER_LENGTH,
    QUOTED_IDENTIFIER_DELIMITER,
)
from sqlbuild.adapter.contract.models import RelationGrant
from sqlbuild.adapter.contract.types import BuiltinAdapter, RelationType
from sqlbuild.adapter.relations.main.cached_relation_exists import cached_relation_exists
from sqlbuild.adapter.relations.main.cached_relation_type import cached_relation_type
from sqlbuild.adapter.relations.main.resolve_qualified_name_parts import (
    resolve_qualified_name_parts,
)
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run._helpers.execution.promotion import (
    carry_table_grants,
    carry_table_owner,
    rebinding_dependent_views,
)
from sqlbuild.executor.run.constants import RUN_DML_FAILED_CODE
from sqlbuild.executor.run.models import BoundViewGuard, FullRefreshRelations
from sqlbuild.runtime.observability.classes.operation_lifecycle import (
    OperationLifecycle,
)

_TABLE_RENAME_MOVES_VIEWS: frozenset[str] = frozenset(
    {BuiltinAdapter.DUCKDB, BuiltinAdapter.MOTHERDUCK}
)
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
        fixed_prefix=REBUILD_RELATION_PREFIX,
        identifier_limit=identifier_limit,
    )
    previous_name: str = _artifact_name(
        logical_name=target_name,
        fixed_prefix=PREVIOUS_RELATION_PREFIX,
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
        grants: tuple[RelationGrant, ...] = (
            carry_table_grants(
                adapter=adapter,
                connection=connection,
                live=(relations.database, relations.schema, relations.target_name),
                replacement=relations.rebuild_qualified,
                statement_recorder=statement_recorder,
            )
            if target_exists
            else ()
        )
        with guard.transaction():
            if target_exists:
                _refuse_views_reading_previous(
                    adapter=adapter, connection=connection, relations=relations
                )
                adapter.drop(
                    connection=connection,
                    destination=relations.previous_qualified,
                    if_exists=True,
                    statement_recorder=statement_recorder,
                )
            with rebinding_dependent_views(
                adapter=adapter,
                connection=connection,
                live=(relations.database, relations.schema, relations.target_name),
                statement_recorder=statement_recorder,
                excluding=guard.views,
            ):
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
        carry_table_owner(
            adapter=adapter,
            connection=connection,
            grants=grants,
            target=relations.target_qualified,
            name=relations.target_name,
            statement_recorder=statement_recorder,
        )
        lifecycle.completed(metadata={"changed_count": 1})


def _refuse_views_reading_previous(
    *, adapter: BaseAdapter, connection: Any, relations: FullRefreshRelations
) -> None:
    """Refuse to drop the previous table while views bound to it still read it."""

    if not adapter.views_bind_to_relation_identity():
        return
    readers: tuple[str, ...] = adapter.list_dependent_view_names(
        connection=connection,
        database=relations.database,
        schema=relations.schema or "",
        name=relations.previous_name,
    )
    if not readers:
        return
    listed: str = ", ".join(readers)
    raise ExecutorInputError(
        f"{listed} still read {relations.previous_qualified}, the table an earlier full refresh "
        "moved aside, so it can't be dropped. The live table was not replaced.",
        code=RUN_DML_FAILED_CODE,
        help=f"re-create {listed} to read {relations.target_qualified}, then build again",
    )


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
    """Swap the rebuild live through the prev name, and name it back if the swap is refused."""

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
    quote: str = QUOTED_IDENTIFIER_DELIMITER
    inner: str = logical_name[1:-1]
    quoted: bool = (
        len(logical_name) >= MIN_QUOTED_IDENTIFIER_LENGTH
        and logical_name[0] == logical_name[-1] == quote
        and quote not in inner.replace(quote * 2, "")
    )
    if quoted:
        fitted_name: str = _fitted_name(
            name=inner.replace(quote * 2, quote),
            fixed_prefix=fixed_prefix,
            identifier_limit=identifier_limit,
        )
        return quote + fitted_name.replace(quote, quote * 2) + quote
    return _fitted_name(
        name=logical_name, fixed_prefix=fixed_prefix, identifier_limit=identifier_limit
    )


def _fitted_name(*, name: str, fixed_prefix: str, identifier_limit: int) -> str:
    available: int = identifier_limit - len(fixed_prefix)
    if len(name) <= available:
        return fixed_prefix + name
    digest: str = hashlib.sha256(name.encode()).hexdigest()[:12]
    fitted: str = name[: max(1, available - len(digest) - 1)]
    return f"{fixed_prefix}{fitted}_{digest}"


def _qualified(*, adapter: BaseAdapter, database: str | None, schema: str | None, name: str) -> str:
    return resolve_qualified_name_parts(
        adapter=adapter, database=database, schema=schema, name=name
    )
