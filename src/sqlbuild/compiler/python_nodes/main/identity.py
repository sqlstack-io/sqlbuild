"""Public Python-node identity computation entrypoint."""

from __future__ import annotations

from collections.abc import Callable, Mapping
from pathlib import Path

from dagnet.python_nodes import models as dagnet_models
from dagnet.python_nodes.main.python_identity import python_identity

from sqlbuild._native import PythonIdentityDependency, PythonNodeIdentity


def build_python_node_identity(
    *,
    node_type: str,
    node_name: str,
    function: Callable[..., object],
    project_dir: Path,
    decorator_config: Mapping[str, object] | None = None,
) -> PythonNodeIdentity:
    """Build read-only identity metadata for one Python node callable, by DagNet's identity rule."""

    identity: dagnet_models.PythonNodeIdentity = python_identity(
        node_type=node_type,
        node_name=node_name,
        function=function,
        project_dir=project_dir,
        decorator_config=decorator_config or {},
    )
    return PythonNodeIdentity(
        node_type=identity.node_type,
        node_name=identity.node_name,
        source_path=identity.source_path,
        source_hash=identity.source_hash,
        definition_hash=identity.definition_hash,
        version_hash=identity.version_hash,
        dependencies=tuple(
            PythonIdentityDependency(
                kind=dependency.kind,
                module=dependency.module,
                qualname=dependency.qualname,
                source_path=dependency.source_path,
                source_hash=dependency.source_hash,
                source_text=dependency.source_text,
            )
            for dependency in identity.dependencies
        ),
        definition_json=identity.definition_json,
        metadata_json=identity.metadata_json,
    )
