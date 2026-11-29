"""Waiting on running steps without missing a Ctrl+C or SIGTERM that a callback caught."""

from __future__ import annotations

from collections.abc import Collection
from concurrent.futures import FIRST_COMPLETED, Future, wait

from sqlbuild._native import CommandTerminated, interrupt_observed, termination_requested
from sqlbuild.executor.python_nodes.constants import STOP_CHECK_SECONDS


def wait_for_ended[ResultT](running: Collection[Future[ResultT]]) -> set[Future[ResultT]]:
    """Wait until one of `running` ends; stop for Ctrl+C or SIGTERM, even one a callback caught."""

    while True:
        if termination_requested():
            raise CommandTerminated("terminated by SIGTERM")
        if interrupt_observed():
            raise KeyboardInterrupt
        done: set[Future[ResultT]]
        done, _ = wait(running, timeout=STOP_CHECK_SECONDS, return_when=FIRST_COMPLETED)
        if done:
            return done
