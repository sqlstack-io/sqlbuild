"""Public decorator API for SQLBuild checks."""

from __future__ import annotations

from collections.abc import Callable, Sequence
from typing import cast

from dagnet.python_nodes.main.apply_check import apply_check
from dagnet.python_nodes.main.read_check_definition import read_check_definition
from dagnet.python_nodes.models import CheckDefinition, NodeSetRef
from dagnet.python_nodes.types import PythonCheckSeverity

from sqlbuild.executor.python_nodes.models import CheckContext, PythonCheckResult
from sqlbuild.python_nodes.models import SqlResourceRef

__all__ = (
    "CheckContext",
    "CheckDefinition",
    "PythonCheckResult",
    "PythonCheckSeverity",
    "check",
    "get_check_definition",
)


def check(
    *,
    depends_on: Callable[..., object]
    | SqlResourceRef
    | NodeSetRef
    | tuple[Callable[..., object] | SqlResourceRef | NodeSetRef, ...]
    | list[Callable[..., object] | SqlResourceRef | NodeSetRef],
    name: str | None = None,
    severity: str | PythonCheckSeverity = PythonCheckSeverity.ERROR,
    tags: Sequence[str] = (),
    group: str | None = None,
    description: str | None = None,
    meta: dict[str, object] | None = None,
    targets: Sequence[str] = (),
) -> Callable[[Callable[..., object]], Callable[..., object]]:
    """Mark a Python function as a SQLBuild check."""

    return apply_check(
        depends_on=tuple(
            cast(list[Callable[..., object] | SqlResourceRef | NodeSetRef], depends_on)
        )
        if isinstance(depends_on, list)
        else depends_on,
        name=name,
        severity=severity,
        tags=tags,
        group=group,
        description=description,
        meta=meta,
        targets=targets,
    )


def get_check_definition(function: Callable[..., object]) -> CheckDefinition | None:
    """Return SQLBuild check metadata from a decorated function, if present."""

    return read_check_definition(function)
