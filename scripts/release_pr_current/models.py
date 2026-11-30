"""What the release PR freshness check reports."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class UnlistedCommit:
    """A releasable commit that lands with a release commit whose changelog does not list it."""

    sha: str
    subject: str
