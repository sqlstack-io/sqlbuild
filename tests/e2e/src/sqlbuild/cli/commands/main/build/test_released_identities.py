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
PROJECT_FILE: str = FIXTURE["files"]["sqlbuild_project.toml"]
RULES: str = "[rules]\nselect = []\n"
CHANGED: str = "Changed: 0 of 7 selected models and seeds run; 7 unchanged are skipped."


@pytest.mark.parametrize(
    "test_case",
    [
        ReleasedIdentityE2ETestCase(
            description="one project file",
            project_file=PROJECT_FILE,
            config_files={},
            expected_changed=CHANGED,
        ),
        ReleasedIdentityE2ETestCase(
            description="rules in the config folder",
            project_file=PROJECT_FILE.replace(RULES, "").replace(
                'adapter = "duckdb"\n', 'adapter = "duckdb"\nconfig_dir = "config"\n'
            ),
            config_files={"config/rules.toml": RULES},
            expected_changed=CHANGED,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_released_project_when_building_then_every_node_keeps_its_released_version(
    test_case: ReleasedIdentityE2ETestCase, tmp_path: Path
) -> None:
    assert RULES in PROJECT_FILE
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="orders_identity",
        repo_files={
            **FIXTURE["files"],
            "sqlbuild_project.toml": test_case.project_file,
            **test_case.config_files,
        },
    )

    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    rebuilt: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--changed"), project_dir=project_dir
    )

    assert built.returncode == 0, built.stdout + built.stderr
    assert query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=(
            "SELECT DISTINCT node_type || ':' || node_name, version_hash "
            "FROM main._sqlbuild_fingerprints ORDER BY 1, 2"
        ),
    ) == sorted(FIXTURE["expected"].items())
    assert rebuilt.returncode == 0, rebuilt.stdout + rebuilt.stderr
    assert test_case.expected_changed in rebuilt.stdout, rebuilt.stdout
