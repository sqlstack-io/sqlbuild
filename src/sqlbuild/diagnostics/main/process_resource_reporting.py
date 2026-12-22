"""Non-degrading debug process resource reporting."""

from __future__ import annotations

from collections.abc import Iterator
from contextlib import contextmanager
from typing import cast

from dagnet.diagnostics.classes.process_resource_tracker import (
    ProcessResourceTracker as DagNetTracker,
)
from dagnet.diagnostics.main.process_resource_reporting import (
    process_resource_reporting as _report,
)

from sqlbuild._native import ProcessResourceTracker


@contextmanager
def process_resource_reporting(*, enabled: bool) -> Iterator[None]:
    """Report debug process resources without changing the wrapped outcome."""

    # DagNet types the sampler concretely. Both expose finish() -> ProcessResourceUsage.
    with _report(
        enabled=enabled,
        tracker_factory=cast(type[DagNetTracker], ProcessResourceTracker),
        logger_name="sqlbuild.process",
    ):
        yield
