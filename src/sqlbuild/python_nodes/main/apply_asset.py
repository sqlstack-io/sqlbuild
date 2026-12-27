"""Bind SQLBuild's column type and native duration grammar to a shared asset."""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import replace
from typing import cast

from dagnet.python_nodes.exceptions import PythonNodeDiscoveryError as DeclarationError
from dagnet.python_nodes.main.apply_asset import apply_asset as shared_asset
from dagnet.python_nodes.main.attach_definition import attach_definition
from dagnet.python_nodes.main.cancel_grace_seconds import cancel_grace_seconds
from dagnet.python_nodes.main.read_asset_definition import read_asset_definition
from dagnet.python_nodes.models import AssetDefinition, ColumnLineageRef, NodeSetRef, RetryPolicy
from dagnet.python_nodes.models import SourceColumnEntry as SharedColumn
from dagnet.python_nodes.types import ColumnLineageRefSpec, PythonNodeColumnSpec

from sqlbuild._native import PythonNodeDiscoveryError, SourceColumnEntry, execution_limit_seconds
from sqlbuild.python_nodes.models import SqlResourceRef


def apply_asset(  # noqa: PLR0913
    *,
    function: Callable[..., object] | None = None,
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

    seconds: int | None = cancel_grace_seconds(
        cancel_grace=cancel_grace, parse=execution_limit_seconds, error=PythonNodeDiscoveryError
    )
    try:
        declaration: Callable[..., object] = shared_asset(
            function=None,
            name=name,
            depends_on=tuple(
                cast(list[Callable[..., object] | SqlResourceRef | NodeSetRef], depends_on)
            )
            if isinstance(depends_on, list)
            else depends_on,
            tags=tags,
            group=group,
            description=description,
            meta=meta,
            columns=cast(Sequence[PythonNodeColumnSpec | SharedColumn], columns),
            _column_class=cast(type[SharedColumn], SourceColumnEntry),
            column_lineage=column_lineage,
            retry=retry,
            for_each=for_each,
            targets=targets,
        )
    except DeclarationError as error:
        raise PythonNodeDiscoveryError(str(error)) from error

    def decorate(inner: Callable[..., object]) -> Callable[..., object]:
        decorated: Callable[..., object] = cast(Callable[..., object], declaration(inner))
        if seconds is None:
            return decorated
        definition: AssetDefinition = cast(AssetDefinition, read_asset_definition(decorated))
        return attach_definition(
            function=decorated,
            attribute_name="__sqlbuild_asset__",
            definition=replace(definition, cancel_grace=cancel_grace, cancel_grace_seconds=seconds),
        )

    return decorate(function) if function is not None else decorate
