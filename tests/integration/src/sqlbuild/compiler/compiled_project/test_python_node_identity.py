from __future__ import annotations

import json
import shutil
from pathlib import Path
from typing import Any, cast

import pytest

from sqlbuild._native import DiscoveredProjectInputs, PythonNodeIdentity, discover_project_inputs
from tests.integration.src.sqlbuild.compiler.compiled_project._test_types import (
    PythonNodeIdentityReachTestCase,
    PythonNodeIdentityTestCase,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files

FIXTURE: dict[str, Any] = json.loads(
    Path("benchmarks/duckshop/edge_cases/orchestration/python_node_identity.json").read_text()
)


@pytest.mark.parametrize(
    "test_case",
    [
        PythonNodeIdentityTestCase(
            description=f"{node} keeps its released identity",
            node=node,
            expected_definition_hash=hashes["definition_hash"],
            expected_version_hash=hashes["version_hash"],
        )
        for node, hashes in FIXTURE["expected"].items()
    ],
    ids=lambda case: case.description,
)
def test_given_released_python_nodes_when_discovering_then_their_identities_are_unchanged(
    test_case: PythonNodeIdentityTestCase, tmp_path: Path
) -> None:
    write_files(project_dir=tmp_path, files=FIXTURE["files"])

    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=tmp_path)

    identities: dict[str, PythonNodeIdentity] = {
        f"{cast(PythonNodeIdentity, function.identity).node_type}:{function.name}": cast(
            PythonNodeIdentity, function.identity
        )
        for function in (*discovered.asset_functions, *discovered.check_functions)
    }
    assert (
        identities[test_case.node].definition_hash,
        identities[test_case.node].version_hash,
    ) == (test_case.expected_definition_hash, test_case.expected_version_hash)


@pytest.mark.parametrize(
    "test_case",
    [
        PythonNodeIdentityReachTestCase(
            description="a project in a folder named env covers its helper",
            project_parent="env",
            expected_dependency_paths=(
                "python/nodes/exports/orders_export/__init__.py",
                "python/nodes/exports/orders_export/asset.py",
                "python/nodes/helpers/formats.py",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_python_asset_calling_a_helper_when_discovering_then_its_identity_covers_it(
    test_case: PythonNodeIdentityReachTestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / test_case.project_parent / "shop"
    shutil.copytree(Path("benchmarks/duckshop/edge_cases/python_identity_reach"), project_dir)
    (project_dir / ".git").mkdir()

    discovered: DiscoveredProjectInputs = discover_project_inputs(project_dir=project_dir)

    identity: PythonNodeIdentity = cast(
        PythonNodeIdentity,
        {function.name: function.identity for function in discovered.asset_functions}[
            "orders_export"
        ],
    )
    assert (
        tuple(sorted(dependency.source_path for dependency in identity.dependencies))
        == test_case.expected_dependency_paths
    )
