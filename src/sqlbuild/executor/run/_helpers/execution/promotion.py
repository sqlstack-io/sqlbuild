"""Relation promotion helpers for run execution lifecycles."""

from __future__ import annotations

import contextlib
from collections.abc import Callable, Iterator
from typing import Any

from dagnet.runtime.observability.constants import RENAME_OPERATION_STRATEGY
from dagnet.runtime.observability.main.canonicalize_operation_adapter import (
    canonicalize_operation_adapter,
)
from dagnet.runtime.observability.models import OperationAttributes

from sqlbuild._native import OPERATION_STRATEGIES
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationGrant
from sqlbuild.adapter.contract.types import PromotionStrategy, RelationType
from sqlbuild.adapter.relations.main.cached_relation_exists import cached_relation_exists
from sqlbuild.adapter.relations.main.cached_relation_type import cached_relation_type
from sqlbuild.adapter.relations.main.invalidate_cached_relations import invalidate_cached_relations
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run.constants import RUN_PROMOTION_FAILED_CODE
from sqlbuild.executor.run.models import BoundViewGuard
from sqlbuild.runtime.observability.classes.operation_lifecycle import (
    OperationLifecycle,
)

_NOT_REPLACED: str = "The live table was not replaced."
_REPLACED: str = "The table was replaced and may now belong to the build's principal."
_HELP: str = (
    "grant the build's role the privileges to read and grant access on the table (MANAGE GRANTS "
    "on Snowflake, MANAGE on Databricks), or the role that owns it, then build again"
)


def promote_relation_to_destination(
    *,
    adapter: BaseAdapter,
    connection: Any,
    origin_relation: str,
    destination_relation: str,
    destination_database: str | None,
    destination_schema: str | None,
    destination_name: str,
    statement_recorder: StatementRecorder,
    bound_views: BoundViewGuard | None = None,
) -> None:
    """Promote an already-created relation into its final destination."""

    guard: BoundViewGuard = bound_views or BoundViewGuard()

    with OperationLifecycle(
        operation_kind="warehouse",
        operation_name="relation_promotion",
        attributes=OperationAttributes(
            phase="promote",
            adapter=canonicalize_operation_adapter(adapter.adapter_name),
            target_kind="relation",
        ),
    ) as lifecycle:
        existing: bool = cached_relation_exists(
            adapter=adapter,
            connection=connection,
            database=destination_database,
            schema=destination_schema,
            name=destination_name,
        )
        strategy: str = _promotion_strategy(adapter=adapter, existing=existing)
        terminal_attributes: OperationAttributes | None = (
            OperationAttributes(strategy=strategy) if strategy in OPERATION_STRATEGIES else None
        )
        relations: tuple[str, str] = (origin_relation, destination_relation)
        try:
            _promote(
                adapter=adapter,
                connection=connection,
                strategy=strategy,
                relations=relations,
                live=(destination_database, destination_schema, destination_name),
                guard=guard,
                statement_recorder=statement_recorder,
            )
        except Exception as error:
            if isinstance(error, ExecutorInputError):
                lifecycle.failed(error=error, attributes=terminal_attributes)
                raise
            live_existing: bool = _live_existence(
                adapter=adapter,
                connection=connection,
                destination=(destination_database, destination_schema, destination_name),
                destination_relation=destination_relation,
            )
            if live_existing != existing:
                strategy = _promotion_strategy(adapter=adapter, existing=live_existing)
                terminal_attributes = (
                    OperationAttributes(strategy=strategy)
                    if strategy in OPERATION_STRATEGIES
                    else None
                )
                try:
                    _promote(
                        adapter=adapter,
                        connection=connection,
                        strategy=strategy,
                        relations=relations,
                        live=(destination_database, destination_schema, destination_name),
                        guard=guard,
                        statement_recorder=statement_recorder,
                    )
                except Exception as retry_error:
                    lifecycle.failed(error=retry_error, attributes=terminal_attributes)
                    raise
                lifecycle.completed(metadata={"changed_count": 1}, attributes=terminal_attributes)
                return
            if not existing or not _dropped_replaced_view(
                adapter=adapter,
                connection=connection,
                destination=(destination_database, destination_schema, destination_name),
                destination_relation=destination_relation,
                statement_recorder=statement_recorder,
            ):
                lifecycle.failed(error=error, attributes=terminal_attributes)
                raise
            try:
                adapter.rename(
                    connection=connection,
                    origin=origin_relation,
                    destination=destination_relation,
                    statement_recorder=statement_recorder,
                )
            except Exception as rename_error:
                lifecycle.failed(error=rename_error, attributes=terminal_attributes)
                raise
        lifecycle.completed(metadata={"changed_count": 1}, attributes=terminal_attributes)


@contextlib.contextmanager
def rebinding_dependent_views(
    *,
    adapter: BaseAdapter,
    connection: Any,
    live: tuple[str | None, str | None, str],
    statement_recorder: StatementRecorder,
    excluding: tuple[tuple[str | None, str], ...] = (),
) -> Iterator[None]:
    """Run the enclosed swap of the live table so views bound to it read the table that replaces it.

    Where a view binds to the table it read, not its name, the view follows the live table as
    the swap moves it aside, which would leave the view reading old rows and block the drop.
    Views in `excluding` are a guard's compatibility views, which the guard itself re-points.
    """

    database, schema, name = live
    rebinds: tuple[str, ...] = adapter.capture_dependent_view_rebinds(
        connection=connection,
        database=database,
        schema=schema or "",
        name=name,
        excluding=excluding,
    )
    if not rebinds:
        yield
        return
    with adapter.transaction(connection):
        yield
        statement_recorder.record_many(rebinds)
        statement: str
        for statement in rebinds:
            _ = adapter.execute(connection=connection, sql=statement)


def _promotion_strategy(*, adapter: BaseAdapter, existing: bool) -> str:
    """Rename into an absent destination; otherwise the adapter's replacement strategy."""

    return RENAME_OPERATION_STRATEGY if not existing else str(adapter.default_promotion_strategy())


def _promote(
    *,
    adapter: BaseAdapter,
    connection: Any,
    strategy: str,
    relations: tuple[str, str],
    live: tuple[str | None, str | None, str],
    guard: BoundViewGuard,
    statement_recorder: StatementRecorder,
) -> None:
    """Move the staged ``origin`` into ``destination``; a swap carries the live table's access."""

    origin_relation, destination_relation = relations
    if strategy == PromotionStrategy.ATOMIC_SWAP:
        carry_table_grants(
            adapter=adapter,
            connection=connection,
            live=live,
            replacement=origin_relation,
            statement_recorder=statement_recorder,
        )
    if strategy == PromotionStrategy.ATOMIC_SWAP:
        with guard.transaction():
            with rebinding_dependent_views(
                adapter=adapter,
                connection=connection,
                live=live,
                statement_recorder=statement_recorder,
                excluding=guard.views,
            ):
                adapter.swap(
                    connection=connection,
                    left=destination_relation,
                    right=origin_relation,
                    statement_recorder=statement_recorder,
                )
            _ = guard.rebind()
            adapter.drop_table(
                connection=connection,
                destination=origin_relation,
                statement_recorder=statement_recorder,
            )
    elif strategy == PromotionStrategy.ATOMIC_REPLACE:
        with guard.transaction():
            adapter.replace_table_from_relation(
                connection=connection,
                destination=destination_relation,
                origin=origin_relation,
                statement_recorder=statement_recorder,
            )
            _ = guard.rebind()
            adapter.drop_table(
                connection=connection,
                destination=origin_relation,
                statement_recorder=statement_recorder,
            )
    elif strategy == RENAME_OPERATION_STRATEGY:
        adapter.rename(
            connection=connection,
            origin=origin_relation,
            destination=destination_relation,
            statement_recorder=statement_recorder,
        )
    else:
        raise ExecutorInputError(f"Unsupported promotion strategy: {strategy}")


def _live_existence(
    *,
    adapter: BaseAdapter,
    connection: Any,
    destination: tuple[str | None, str | None, str],
    destination_relation: str,
) -> bool:
    """Read the destination's existence again, past what this build remembered of it."""

    invalidate_cached_relations(adapter=adapter, qualified_names=(destination_relation,))
    database, schema, name = destination
    return cached_relation_exists(
        adapter=adapter, connection=connection, database=database, schema=schema, name=name
    )


def _dropped_replaced_view(
    *,
    adapter: BaseAdapter,
    connection: Any,
    destination: tuple[str | None, str | None, str],
    destination_relation: str,
    statement_recorder: StatementRecorder,
) -> bool:
    """Drop the live destination when it is a view a table cannot replace; whether it was one."""

    database, schema, name = destination
    existing: RelationType | None = cached_relation_type(
        adapter=adapter, connection=connection, database=database, schema=schema, name=name
    )
    if existing != RelationType.VIEW:
        return False
    adapter.drop_view(
        connection=connection,
        destination=destination_relation,
        if_exists=True,
        statement_recorder=statement_recorder,
    )
    return True


def kept_table_grants(
    *, adapter: BaseAdapter, connection: Any, live: tuple[str | None, str | None, str]
) -> tuple[RelationGrant, ...]:
    """The live table's grants and owner, read before anything replaces it."""

    database, schema, name = live
    try:
        return adapter.read_kept_table_grants(
            connection=connection, database=database, schema=schema, name=name
        )
    except Exception as error:
        raise _refusal(name=name, error=error, outcome=_NOT_REPLACED) from error


def apply_kept_grants(
    *,
    adapter: BaseAdapter,
    connection: Any,
    grants: tuple[RelationGrant, ...],
    replacement: str,
    name: str,
    outcome: str = _NOT_REPLACED,
    statement_recorder: StatementRecorder,
) -> None:
    """Give the live ``replacement`` the grants and owner from `kept_table_grants`, or fail."""

    _run_kept(
        adapter=adapter,
        connection=connection,
        grants=grants,
        render=lambda: (
            *adapter.render_kept_table_grants(
                connection=connection, grants=grants, destination=replacement
            ),
            *adapter.render_kept_table_owner(
                connection=connection, grants=grants, destination=replacement
            ),
        ),
        refusal=(name, outcome),
        statement_recorder=statement_recorder,
    )


def carry_table_grants(
    *,
    adapter: BaseAdapter,
    connection: Any,
    live: tuple[str | None, str | None, str],
    replacement: str,
    statement_recorder: StatementRecorder,
) -> tuple[RelationGrant, ...]:
    """Give ``replacement`` the live table's grants before it replaces it; return what was read."""

    grants: tuple[RelationGrant, ...] = kept_table_grants(
        adapter=adapter, connection=connection, live=live
    )
    _run_kept(
        adapter=adapter,
        connection=connection,
        grants=grants,
        render=lambda: adapter.render_kept_table_grants(
            connection=connection, grants=grants, destination=replacement
        ),
        refusal=(live[2], _NOT_REPLACED),
        statement_recorder=statement_recorder,
    )
    return grants


def carry_table_owner(
    *,
    adapter: BaseAdapter,
    connection: Any,
    grants: tuple[RelationGrant, ...],
    target: str,
    name: str,
    statement_recorder: StatementRecorder,
) -> None:
    """Hand the promoted ``target`` to the replaced table's owner, once the renames are done."""

    _run_kept(
        adapter=adapter,
        connection=connection,
        grants=grants,
        render=lambda: adapter.render_kept_table_owner(
            connection=connection, grants=grants, destination=target
        ),
        refusal=(name, _REPLACED),
        statement_recorder=statement_recorder,
    )


def _run_kept(
    *,
    adapter: BaseAdapter,
    connection: Any,
    grants: tuple[RelationGrant, ...],
    render: Callable[[], tuple[str, ...]],
    refusal: tuple[str, str],
    statement_recorder: StatementRecorder,
) -> None:
    if not grants:
        return
    try:
        statements: tuple[str, ...] = render()
        statement_recorder.record_many(statements)
        for statement in statements:
            adapter.execute(connection=connection, sql=statement)
    except Exception as error:
        name, outcome = refusal
        raise _refusal(name=name, error=error, outcome=outcome) from error


def _refusal(*, name: str, error: Exception, outcome: str) -> ExecutorInputError:
    return ExecutorInputError(
        f"could not give the rebuild of '{name}' the grants and owner of its live table: "
        f"{error}. {outcome}",
        code=RUN_PROMOTION_FAILED_CODE,
        help=_HELP,
    )
