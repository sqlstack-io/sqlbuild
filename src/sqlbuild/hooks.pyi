from collections.abc import Callable
from typing import overload

from dagnet.python_nodes.models import HookDefinition as HookDefinition
from dagnet.python_nodes.models import SqlResourceRef
from sqlbuild.executor.run.models import HookContext as HookContext
from sqlbuild.executor.run.models import HookSkipResult as HookSkipResult

__all__ = ("HookContext", "HookDefinition", "HookSkipResult", "get_hook_definition", "hook")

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
