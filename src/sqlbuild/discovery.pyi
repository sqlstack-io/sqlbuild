from collections.abc import Callable, Sequence
from typing import overload

from dagnet.python_nodes.models import DiscoverDefinition as DiscoverDefinition
from dagnet.python_nodes.models import Discovered as Discovered
from dagnet.python_nodes.models import Item as Item

__all__ = ("DiscoverDefinition", "Discovered", "Item", "discover", "get_discover_definition")

@overload
def discover(function: Callable[..., object]) -> Callable[..., object]: ...
@overload
def discover(
    *, name: str | None = None, check_every: str | None = None, targets: Sequence[str] = ()
) -> Callable[[Callable[..., object]], Callable[..., object]]: ...
def get_discover_definition(function: Callable[..., object]) -> DiscoverDefinition | None: ...
