"""Restore SQL resource references in discovered items."""

from collections.abc import Mapping, Sequence
from functools import partial

from dagnet.python_nodes._helpers.discovered_results import item_dependency_refs as restore
from dagnet.python_nodes.exceptions import PythonNodeDiscoveryError as DeclarationError
from dagnet.python_nodes.models import DiscoveredItemRef, NodeSetRef, ResourceRef

from sqlbuild._native import PythonNodeDiscoveryError
from sqlbuild.python_nodes.models import SqlResourceRef
from sqlbuild.python_nodes.types import SqlResourceRefKind


def item_dependency_refs(
    *, depends_on: Sequence[Mapping[str, object]]
) -> tuple[DiscoveredItemRef | ResourceRef | NodeSetRef, ...]:
    try:
        return restore(
            depends_on=depends_on,
            resource_refs={
                kind.value: partial(SqlResourceRef, kind) for kind in SqlResourceRefKind
            },
        )
    except DeclarationError as error:
        raise PythonNodeDiscoveryError(str(error)) from error
