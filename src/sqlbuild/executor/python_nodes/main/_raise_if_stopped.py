"""Stop for SIGTERM or a Ctrl+C the command has seen, even one whose interrupt a callback caught."""

from __future__ import annotations

from sqlbuild._native import CommandTerminated, interrupt_observed, termination_requested


def raise_if_stopped() -> None:
    """Raise for SIGTERM or a Ctrl+C the command has seen, as their interrupts would have."""

    if termination_requested():
        raise CommandTerminated("terminated by SIGTERM")
    if interrupt_observed():
        raise KeyboardInterrupt
