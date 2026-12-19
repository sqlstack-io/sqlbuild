"""E2E coverage that a key a DuckDB connection doesn't take is refused before the warehouse is touched."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    ConnectionStorageKeyBuildE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    run_sqb,
)


@pytest.mark.parametrize(
    "test_case",
    [
        ConnectionStorageKeyBuildE2ETestCase(
            description="a storage version key is refused like any unknown connection key",
            connection_key="storage_compatibility_version",
            expected_problem=(
                "storage_compatibility_version isn't a duckdb connection key; "
                "check its spelling against the duckdb adapter's connection settings"
            ),
        ),
        ConnectionStorageKeyBuildE2ETestCase(
            description="an unknown connection key is refused",
            connection_key="unknown_option",
            expected_problem=(
                "unknown_option isn't a duckdb connection key; "
                "check its spelling against the duckdb adapter's connection settings"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_unknown_key_in_connection_when_building_then_it_is_refused_before_the_warehouse_opens(
    test_case: ConnectionStorageKeyBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="storage_key",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "storage_key"\nadapter = "duckdb"\n\n'
                f'[connection]\ndatabase = "warehouse.duckdb"\n{test_case.connection_key} = "latest"\n'
            ),
            "sql/models/orders.sql": "MODEL (description 'Test model orders.');\nSELECT 1 AS order_id\n",
        },
    )

    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert built.returncode != 0, built.stdout + built.stderr
    assert test_case.expected_problem in built.stdout + built.stderr
    assert not (project_dir / "warehouse.duckdb").exists()
