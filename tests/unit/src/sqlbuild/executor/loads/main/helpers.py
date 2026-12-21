"""What a sink's delivery does inside its sessions' block, for the sink session tests."""

from __future__ import annotations


def deliver() -> None:
    """A delivery that writes and returns."""

    return None


def fail_delivery() -> None:
    """A delivery that fails partway."""

    raise RuntimeError("delivery failed")
