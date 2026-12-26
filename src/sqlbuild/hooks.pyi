from collections.abc import Callable
from typing import overload

from sqlbuild.executor.run.models import HookContext as HookContext
from sqlbuild.executor.run.models import HookRelation as HookRelation
from sqlbuild.executor.run.models import HookSkipResult as HookSkipResult
from sqlbuild.executor.run.types import HookPhase as HookPhase
from sqlbuild.python_nodes.models import HookDefinition as HookDefinition
from sqlbuild.python_nodes.models import SqlResourceRef

__all__ = (
    "HookContext",
    "HookDefinition",
    "HookPhase",
    "HookRelation",
    "HookSkipResult",
    "get_hook_definition",
    "hook",
)

@overload
def hook(function: Callable[..., object]) -> Callable[..., object]: ...
@overload
def hook(
    *,
    name: str | None = None,
    description: str | None = None,
    reads: SqlResourceRef | tuple[SqlResourceRef, ...] | list[SqlResourceRef] = (),
) -> Callable[[Callable[..., object]], Callable[..., object]]: ...
def get_hook_definition(function: Callable[..., object]) -> HookDefinition | None: ...
