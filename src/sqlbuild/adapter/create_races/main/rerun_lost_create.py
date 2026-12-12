"""Creates of a missing object that lose a race with another session creating the same object."""

import time
from collections.abc import Callable

from sqlbuild.adapter.create_races.constants import (
    CREATE_RACE_ATTEMPTS,
    CREATE_RACE_PAUSE_SECONDS,
    IDEMPOTENT_CREATE_PATTERN,
)
from sqlbuild.runtime.observability.classes.statement_lifecycle import StatementLifecycle


def rerun_lost_create[T](*, run: Callable[[], T], sql: str, conflicts: tuple[str, ...]) -> T:
    """`run()`, rerun after a pause while `sql` creates a missing object and hits `conflicts`."""

    attempt: int = 1
    while True:
        try:
            return run()
        except Exception as error:
            text: str = str(error).lower()
            if (
                attempt == CREATE_RACE_ATTEMPTS
                or IDEMPOTENT_CREATE_PATTERN.match(sql) is None
                or not any(fragment in text for fragment in conflicts)
            ):
                raise
        StatementLifecycle.discard_failed_attempt()
        time.sleep(CREATE_RACE_PAUSE_SECONDS * 2 ** (attempt - 1))
        attempt += 1
