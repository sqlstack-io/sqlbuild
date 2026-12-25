from collections.abc import Callable, Sequence
from typing import overload

from dagnet.python_nodes.models import NodeSetRef

from sqlbuild._native import SourceColumnEntry as SourceColumnEntry
from sqlbuild._native import SourceWriteStrategy as SourceWriteStrategy
from sqlbuild.executor.load.classes.loader_context import LoaderContext as LoaderContext
from sqlbuild.executor.load.models import LoaderRelationRef as LoaderRelationRef
from sqlbuild.executor.load.models import LoaderResult as LoaderResult
from sqlbuild.executor.load.models import LoaderSkipResult as LoaderSkipResult
from sqlbuild.python_nodes.models import LoaderDefinition as LoaderDefinition
from sqlbuild.python_nodes.types import LoaderColumnSpec as LoaderColumnSpec

__all__ = (
    "LoaderColumnSpec",
    "LoaderContext",
    "LoaderDefinition",
    "LoaderRelationRef",
    "LoaderResult",
    "LoaderSkipResult",
    "SourceColumnEntry",
    "SourceWriteStrategy",
    "get_loader_definition",
    "loader",
)

@overload
def loader(function: Callable[..., object]) -> Callable[..., object]: ...
@overload
def loader(
    *,
    name: str | None = None,
    depends_on: tuple[Callable[..., object] | NodeSetRef, ...]
    | list[Callable[..., object] | NodeSetRef] = (),
    connection: str | None = None,
    destination: str | None = None,
    columns: Sequence[LoaderColumnSpec | SourceColumnEntry] = (),
    description: str | None = None,
    targets: Sequence[str] = (),
    **settings: object,
) -> Callable[[Callable[..., object]], Callable[..., object]]: ...
def get_loader_definition(function: Callable[..., object]) -> LoaderDefinition | None: ...
