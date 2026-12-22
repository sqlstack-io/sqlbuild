"""Shared view recreation operation over an already-resolved destination and SQL."""

from __future__ import annotations

import time
from typing import Any

from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.executor.clone.models import CloneItemResult
from sqlbuild.executor.clone.types import CloneAction, CloneStatus
from sqlbuild.executor.scheduling.main._failed_result import failed_result
from sqlbuild.executor.scheduling.main._node_error_code import node_error_code
from sqlbuild.runtime.observability.classes.operation_lifecycle import OperationLifecycle


def recreate_view_by_names(
    *,
    name: str,
    origin_relation: str,
    destination_relation: str,
    view_sql: str,
    adapter: BaseAdapter,
    connection: Any,
) -> CloneItemResult:
    """Recreate the destination view from SQL, returning a timed item result."""

    recorder: StatementRecorder = StatementRecorder()
    start: float = time.monotonic()
    try:
        with OperationLifecycle(operation_kind="clone", operation_name="clone_relation_transfer"):
            adapter.create_view_as(
                connection=connection,
                destination=destination_relation,
                sql=view_sql,
                statement_recorder=recorder,
            )
    except Exception as exc:
        return failed_result(
            CloneItemResult,
            error=exc,
            code=node_error_code(exc),
            name=name,
            origin_relation=origin_relation,
            destination_relation=destination_relation,
            duration_seconds=time.monotonic() - start,
            executed_statements=recorder.snapshot(),
        )
    return CloneItemResult(
        name=name,
        action=CloneAction.RECREATED_VIEW,
        status=CloneStatus.SUCCESS,
        origin_relation=origin_relation,
        destination_relation=destination_relation,
        duration_seconds=time.monotonic() - start,
        executed_statements=recorder.snapshot(),
    )
