"""E2E tests that a build keeps the version identities a released SQLBuild stored."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import ReleasedIdentityE2ETestCase
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

FIXTURE: dict[str, Any] = json.loads(
    Path("benchmarks/duckshop/edge_cases/orchestration/released_identities.json").read_text()
)


@pytest.mark.parametrize(
    "test_case",
    [
        ReleasedIdentityE2ETestCase(
            description=f"{node} keeps its released version",
            node=node,
            expected_version_hash=version_hash,
        )
        for node, version_hash in FIXTURE["expected"].items()
    ],
    ids=lambda case: case.description,
)
def test_given_a_released_project_when_building_then_each_node_stores_its_released_version(
    test_case: ReleasedIdentityE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="orders_identity", repo_files=FIXTURE["files"]
    )

    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert built.returncode == 0, built.stdout + built.stderr
    kind, name = test_case.node.split(":", 1)
    assert query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=(
            "SELECT DISTINCT version_hash FROM main._sqlbuild_fingerprints "
            f"WHERE node_type = '{kind}' AND node_name = '{name}'"
        ),
    ) == [(test_case.expected_version_hash,)]
