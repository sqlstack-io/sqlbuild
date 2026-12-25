"""Public staged-relation promotion shared by build-aside rebuilds and model migrations."""

from __future__ import annotations

from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import RelationGrant
from sqlbuild.executor.run._helpers.execution.promotion import (
    carry_table_grants,
    carry_table_owner,
    rebinding_dependent_views,
)
from sqlbuild.executor.run._helpers.materializations.full_refresh import (
    promote_staged_relation as _promote_staged_relation,
)


def promote_staged_relation(
    *,
    adapter: BaseAdapter,
    connection: Any,
    target: tuple[str | None, str | None, str],
    target_qualified: str,
    staged_qualified: str,
    displaced_qualified: str,
    target_exists: bool,
    statement_recorder: StatementRecorder,
) -> None:
    """Promote a staged relation into `target`, keeping a live target's grants, owner and views."""

    grants: tuple[RelationGrant, ...] = (
        carry_table_grants(
            adapter=adapter,
            connection=connection,
            live=target,
            replacement=staged_qualified,
            statement_recorder=statement_recorder,
        )
        if target_exists
        else ()
    )
    with rebinding_dependent_views(
        adapter=adapter,
        connection=connection,
        live=target,
        statement_recorder=statement_recorder,
    ):
        _ = _promote_staged_relation(
            adapter=adapter,
            connection=connection,
            target_qualified=target_qualified,
            staged_qualified=staged_qualified,
            displaced_qualified=displaced_qualified,
            target_exists=target_exists,
            statement_recorder=statement_recorder,
        )
    _ = carry_table_owner(
        adapter=adapter,
        connection=connection,
        grants=grants,
        target=target_qualified,
        name=target[2],
        statement_recorder=statement_recorder,
    )
