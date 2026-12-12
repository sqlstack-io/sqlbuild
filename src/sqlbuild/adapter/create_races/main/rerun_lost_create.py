"""Creates of a missing object that lose a race with another session creating the same object."""

import time
from collections.abc import Callable

from sqlbuild.adapter.create_races.constants import (
    CREATE_RACE_ATTEMPTS,
    CREATE_RACE_PAUSE_SECONDS,
    IDEMPOTENT_CREATE_PATTERN,
    STATEMENT_SEPARATOR,
)
from sqlbuild.runtime.observability.classes.statement_lifecycle import StatementLifecycle


def rerun_lost_create[T](*, run: Callable[[], T], sql: str, conflicts: tuple[str, ...]) -> T:
    """`run()`, rerun while one-statement `sql` creates a missing object and hits `conflicts`."""

    rerunnable: bool = IDEMPOTENT_CREATE_PATTERN.match(
        sql
    ) is not None and STATEMENT_SEPARATOR not in sql.strip().rstrip(STATEMENT_SEPARATOR)
    lost: Exception | None = None
    attempt: int = 1
    while True:
        try:
            return run()
        except Exception as error:
            if lost is not None and error.__cause__ is None:
                error.__cause__ = lost
            if (
                not rerunnable
                or attempt == CREATE_RACE_ATTEMPTS
                or not any(fragment in str(error).lower() for fragment in conflicts)
            ):
                raise
            lost = error
        StatementLifecycle.discard_failed_attempt()
        time.sleep(CREATE_RACE_PAUSE_SECONDS * 2 ** (attempt - 1))
        attempt += 1
