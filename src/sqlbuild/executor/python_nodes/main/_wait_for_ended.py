"""Waiting on running steps without missing a Ctrl+C or SIGTERM that a callback caught."""

from __future__ import annotations

from collections.abc import Collection
from concurrent.futures import FIRST_COMPLETED, Future, wait

from sqlbuild.executor.python_nodes.constants import STOP_CHECK_SECONDS
from sqlbuild.executor.python_nodes.main._raise_if_stopped import raise_if_stopped


def wait_for_ended[ResultT](running: Collection[Future[ResultT]]) -> set[Future[ResultT]]:
    """Wait for one of `running` to end; stop for Ctrl+C or SIGTERM, even one a callback caught."""

    while True:
        _ = raise_if_stopped()
        done: set[Future[ResultT]]
        done, _ = wait(running, timeout=STOP_CHECK_SECONDS, return_when=FIRST_COMPLETED)
        if done:
            return done
