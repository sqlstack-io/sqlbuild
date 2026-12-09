"""Cancel a run's warehouse statements and confirm none is still running."""

from __future__ import annotations

import time
from collections.abc import Callable, Hashable, Sequence

from sqlbuild.adapter.contract.constants import (
    RUN_ID_PATTERN,
    RUN_STATEMENTS_CONFIRM_SECONDS,
    RUN_STATEMENTS_POLL_SECONDS,
)
from sqlbuild.adapter.contract.exceptions import RunStatementsUnconfirmedError
from sqlbuild.adapter.contract.models import RunStatementsCancellation


def stop_run_statements[StatementT: Hashable](
    *,
    run_id: str,
    statements: str,
    list_running: Callable[[], Sequence[StatementT]],
    cancel: Callable[[StatementT], None],
    confirm_seconds: float = RUN_STATEMENTS_CONFIRM_SECONDS,
    poll_seconds: float = RUN_STATEMENTS_POLL_SECONDS,
) -> RunStatementsCancellation:
    """Cancel what `list_running` finds until it finds nothing; any error or a timeout fails closed.

    `statements` names them in the reason, such as "BigQuery jobs". A statement that appears while
    waiting is cancelled too, so a run that is still submitting work can't slip past the check, and
    one still listed is asked again, since a warehouse can drop a cancel sent while a statement
    starts. `cancelled` in the result counts distinct statements. Run
    IDs are letters, digits, `_` and `-`, so callers may write one into SQL as it is.
    """

    if not RUN_ID_PATTERN.fullmatch(run_id):
        return RunStatementsCancellation(
            confirmed=False, reason=f"can't confirm {statements} stopped: {run_id!r} isn't a run ID"
        )
    cancelled: set[StatementT] = set()
    deadline: float = time.monotonic() + confirm_seconds
    try:
        while True:
            running: tuple[StatementT, ...] = tuple(list_running())
            if not running:
                return RunStatementsCancellation(confirmed=True, cancelled=len(cancelled))
            if time.monotonic() >= deadline:
                return RunStatementsCancellation(
                    confirmed=False,
                    cancelled=len(cancelled),
                    reason=(
                        f"can't confirm run {run_id}'s {statements} stopped: {len(running)} still "
                        f"running {confirm_seconds:g} s after they were cancelled"
                    ),
                )
            statement: StatementT
            for statement in running:
                cancel(statement)
                cancelled.add(statement)
            time.sleep(poll_seconds)
    except RunStatementsUnconfirmedError as error:
        return RunStatementsCancellation(
            confirmed=False, cancelled=len(cancelled), reason=error.reason
        )
    except Exception as error:
        return RunStatementsCancellation(
            confirmed=False,
            cancelled=len(cancelled),
            reason=f"can't confirm run {run_id}'s {statements} stopped: {error}",
        )
