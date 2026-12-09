"""Whether a connection could stop a lost run's warehouse statements, checked at start-up."""

from __future__ import annotations

import uuid
from typing import Any

from sqlbuild.adapter.contract.classes.strict_adapter import StrictAdapter
from sqlbuild.adapter.contract.constants import ACCESS_CHECK_RUN_PREFIX
from sqlbuild.adapter.contract.models import RunStatementsCancellation


def run_statements_access(adapter: StrictAdapter, *, connection: Any) -> str | None:
    """Why `connection` couldn't stop a lost run's statements; `None` when it can.

    Looks for a run that sent nothing, as the connection's own user, the way taking over a lost
    run's nodes looks for its statements.
    """

    run_id: str = f"{ACCESS_CHECK_RUN_PREFIX}{uuid.uuid4().hex}"
    try:
        expression: str | None = adapter.render_current_warehouse_user()
        rows: tuple[tuple[object, ...], ...] = (
            adapter.query(connection=connection, sql=f"SELECT {expression}", limit=1).rows
            if expression is not None
            else ()
        )
        user: object | None = next(iter(rows), (None,))[0]
        result: RunStatementsCancellation = adapter.cancel_run_statements(
            connection=connection,
            run_id=run_id,
            principal=None if user is None else str(user),
            untagged_statements=0,
        )
    except Exception as error:
        return f"can't confirm a lost run's statements stopped: {error}"
    if result.confirmed:
        return None
    return (result.reason or "").replace(f"run {run_id}'s", "a lost run's", 1)
