"""Public decorator API for SQLBuild assets."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence

from dagnet.python_nodes.main.read_asset_definition import read_asset_definition
from dagnet.python_nodes.models import AssetDefinition, ColumnLineageRef, NodeSetRef
from dagnet.python_nodes.types import ColumnLineageRefSpec, PythonNodeColumnSpec

from sqlbuild._native import SourceColumnEntry
from sqlbuild.compiler.python_nodes.types import SkipMode
from sqlbuild.executor.node_results.models import NodeResultEnvelope as NodeResultEnvelope
from sqlbuild.executor.python_nodes.models import AssetContext
from sqlbuild.executor.python_nodes.models import DiscoveredContext as DiscoveredContext
from sqlbuild.executor.python_nodes.models import PythonNodeResult as PythonNodeResult
from sqlbuild.executor.python_nodes.models import PythonNodeSkipResult as PythonNodeSkipResult
from sqlbuild.python_nodes.main.apply_asset import apply_asset
from sqlbuild.python_nodes.models import RetryPolicy, SqlResourceRef

__all__ = (
    "AssetContext",
    "AssetDefinition",
    "ColumnLineageRef",
    "ColumnLineageRefSpec",
    "DiscoveredContext",
    "NodeResultEnvelope",
    "PythonNodeColumnSpec",
    "PythonNodeResult",
    "PythonNodeSkipResult",
    "SkipMode",
    "asset",
    "get_asset_definition",
)


def asset(  # noqa: PLR0913
    function: Callable[..., object] | None = None,
    *,
    name: str | None = None,
    depends_on: Callable[..., object]
    | SqlResourceRef
    | NodeSetRef
    | tuple[Callable[..., object] | SqlResourceRef | NodeSetRef, ...]
    | list[Callable[..., object] | SqlResourceRef | NodeSetRef] = (),
    tags: Sequence[str] = (),
    group: str | None = None,
    description: str | None = None,
    meta: dict[str, object] | None = None,
    columns: Sequence[PythonNodeColumnSpec | SourceColumnEntry] = (),
    column_lineage: Mapping[str, Sequence[ColumnLineageRefSpec | ColumnLineageRef]] | None = None,
    retry: RetryPolicy | None = None,
    for_each: Callable[..., object] | None = None,
    targets: Sequence[str] = (),
    cancel_grace: str | None = None,
) -> Callable[..., object] | Callable[[Callable[..., object]], Callable[..., object]]:
    """Mark a function as an asset; `for_each` makes one per item, `targets` limits its targets."""

    return apply_asset(
        function=function,
        name=name,
        depends_on=depends_on,
        tags=tags,
        group=group,
        description=description,
        meta=meta,
        columns=columns,
        column_lineage=column_lineage,
        retry=retry,
        for_each=for_each,
        targets=targets,
        cancel_grace=cancel_grace,
    )


def get_asset_definition(function: Callable[..., object]) -> AssetDefinition | None:
    """Return SQLBuild asset metadata from a decorated function, if present."""

    return read_asset_definition(function)
