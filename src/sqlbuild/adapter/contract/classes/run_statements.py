"""Steps adapters share to cancel a run's warehouse statements and confirm they stopped."""

from __future__ import annotations

import time
from collections.abc import Callable, Hashable, Sequence
from typing import Any, cast

from sqlbuild.adapter.contract.constants import (
    RUN_ID_PATTERN,
    RUN_STATEMENTS_CONFIRM_SECONDS,
    RUN_STATEMENTS_POLL_SECONDS,
    SAME_CREDENTIALS_REMEDY,
    UNRECORDED_PRINCIPAL,
    UNTAGGED_STATEMENTS_MESSAGE,
)
from sqlbuild.adapter.contract.models import RunStatementsCancellation


class RunStatementsMixin:
    """Find, cancel and confirm a run's statements, failing closed on anything uncertain."""

    def _stop_run_statements[StatementT: Hashable](
        self,
        *,
        run_id: str,
        statements: str,
        list_running: Callable[[], Sequence[StatementT]],
        cancel: Callable[[StatementT], None],
        untagged_statements: int,
    ) -> RunStatementsCancellation:
        """Cancel what `list_running` finds until it finds nothing; untagged statements fail."""

        if not RUN_ID_PATTERN.fullmatch(run_id):
            return RunStatementsCancellation(
                confirmed=False,
                reason=f"can't confirm {statements} stopped: {run_id!r} isn't a run ID",
            )
        cancelled: set[StatementT] = set()
        deadline: float = time.monotonic() + RUN_STATEMENTS_CONFIRM_SECONDS
        try:
            while True:
                running: tuple[StatementT, ...] = tuple(list_running())
                if not running:
                    return self._finished(
                        run_id=run_id,
                        statements=statements,
                        cancelled=len(cancelled),
                        untagged_statements=untagged_statements,
                    )
                if time.monotonic() >= deadline:
                    return self._unconfirmed(
                        run_id=run_id,
                        statements=statements,
                        detail=(
                            f"{len(running)} still running {RUN_STATEMENTS_CONFIRM_SECONDS:g} s "
                            "after they were cancelled"
                        ),
                        cancelled=len(cancelled),
                    )
                statement: StatementT
                for statement in running:
                    cancel(statement)
                    cancelled.add(statement)
                time.sleep(RUN_STATEMENTS_POLL_SECONDS)
        except Exception as error:
            return self._unconfirmed(
                run_id=run_id, statements=statements, detail=str(error), cancelled=len(cancelled)
            )

    def _stop_own_run_statements[StatementT: Hashable](
        self,
        *,
        connection: Any,
        run_id: str,
        principal: str | None,
        statements: str,
        list_running: Callable[[], Sequence[StatementT]],
        cancel: Callable[[StatementT], None],
        untagged_statements: int,
    ) -> RunStatementsCancellation:
        """Stop the run's statements when this run process ran them.

        Another principal's statements fail closed.
        """

        try:
            worker: str | None = self._warehouse_user(connection=connection)
        except Exception as error:
            return self._unconfirmed(run_id=run_id, statements=statements, detail=str(error))
        if principal is None or principal != worker:
            return self._unconfirmed(
                run_id=run_id,
                statements=statements,
                detail=self._other_principal_detail(
                    ran_as=principal, worker=worker, remedy=SAME_CREDENTIALS_REMEDY
                ),
            )
        return self._stop_run_statements(
            run_id=run_id,
            statements=statements,
            list_running=list_running,
            cancel=cancel,
            untagged_statements=untagged_statements,
        )

    def _finished(
        self, *, run_id: str, statements: str, cancelled: int, untagged_statements: int
    ) -> RunStatementsCancellation:
        """Confirmed once none are listed, unless some were sent without the run's tag."""

        if untagged_statements:
            return self._unconfirmed(
                run_id=run_id,
                statements=statements,
                detail=UNTAGGED_STATEMENTS_MESSAGE.format(count=untagged_statements),
                cancelled=cancelled,
            )
        return RunStatementsCancellation(confirmed=True, cancelled=cancelled)

    def _warehouse_user(self, *, connection: Any) -> str | None:
        """The principal this connection runs as, read the way the runs table records it."""

        adapter: Any = cast(Any, self)
        expression: str | None = adapter.render_current_warehouse_user()
        if expression is None:
            return None
        rows: tuple[tuple[object, ...], ...] = adapter.query(
            connection=connection, sql=f"SELECT {expression}", limit=1
        ).rows
        user: object | None = next(iter(rows), (None,))[0]
        return None if user is None else str(user)

    def _other_principal_detail(
        self, *, ran_as: str | None, worker: str | None, remedy: str
    ) -> str:
        """Both principals, and what would let this run process see and cancel the other's work."""

        return (
            f"they ran as {ran_as or UNRECORDED_PRINCIPAL}, "
            f"this run process is {worker or UNRECORDED_PRINCIPAL}. {remedy}"
        )

    def _unconfirmed(
        self, *, run_id: str, statements: str, detail: str, cancelled: int = 0
    ) -> RunStatementsCancellation:
        """An unconfirmed result whose reason names the run, its statements and why."""

        return RunStatementsCancellation(
            confirmed=False,
            cancelled=cancelled,
            reason=f"can't confirm run {run_id}'s {statements} stopped: {detail}",
        )
