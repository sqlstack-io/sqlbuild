"""Public operation for writing a loader's or a load's result as a node result."""

from __future__ import annotations

from dataclasses import replace

from sqlbuild.executor.load.models import LoadExecutionResult
from sqlbuild.executor.node_results.classes.direct_store import DirectNodeResultStore
from sqlbuild.executor.node_results.models import NodeResultRecord
from sqlbuild.executor.scheduling.types import ExecutionStatus
from sqlbuild.runtime.execution_limits.exceptions import ExecutionDurationLimitError


def persist_node_result(
    *,
    result_store: DirectNodeResultStore | None,
    node: tuple[str, str],
    result: LoadExecutionResult,
    run_id: str,
    details: tuple[dict[str, object], str | None],
) -> LoadExecutionResult:
    """`result` once written as `node`; a failed one it can't write keeps its error and warns."""

    if result_store is None or result_store.connection is None:
        return result
    try:
        _ = _write(
            result_store=result_store, node=node, result=result, run_id=run_id, details=details
        )
    except ExecutionDurationLimitError:
        raise
    except Exception as error:
        if result.status != ExecutionStatus.FAILED:
            raise
        return replace(
            result,
            warning_messages=(
                *result.warning_messages,
                f"Its node result row was not recorded: {type(error).__name__}: {error}",
            ),
        )
    return result


def _write(
    *,
    result_store: DirectNodeResultStore,
    node: tuple[str, str],
    result: LoadExecutionResult,
    run_id: str,
    details: tuple[dict[str, object], str | None],
) -> None:
    node_type, node_name = node
    metadata, error_message = details
    result_store.write(
        NodeResultRecord(
            node_type=node_type,
            node_name=node_name,
            target_database=result_store.database,
            target_schema=result_store.schema,
            target_name=None,
            run_id=run_id,
            status=result.status.value,
            payload=result.result_payload,
            metadata=metadata,
            error_message=error_message,
            materialized=result.result_materialized,
        )
    )
