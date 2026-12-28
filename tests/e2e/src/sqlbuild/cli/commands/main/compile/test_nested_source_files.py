"""Source files in folders below `sql/sources/` are read as files directly in it are: their sources and loads compile, a broken one fails naming its path, and a name declared in two folders is a duplicate."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    NestedSourceFilesListedTestCase,
    NestedSourceFilesTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_PROJECT_TOML: str = (
    'name = "shop"\nadapter = "duckdb"\n\n'
    '[connections.landing]\nkind = "filesystem"\nroot = "landing"\n'
)
_PROBE_MODEL: str = (
    "MODEL (description 'Probed orders.');\n\nSELECT order_id FROM __source(\"nested_probe\")\n"
)
_ORDERS: str = "sources:\n  - name: raw_orders\n    description: Orders.\n"
_PROBE: str = "sources:\n  - name: nested_probe\n    description: A probe in a folder.\n"
_SHOP_LOAD: str = (
    "load:\n  name: shop\n  kind: files\n  connection: landing\n"
    "  path: orders/\n  format: csv\n  table_name: shop__orders\n"
    "sources:\n  - name: shop__orders\n    description: Orders the shop load fills.\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        NestedSourceFilesListedTestCase(
            description="a source and a load in folders compile and are nodes",
            source_files={
                "sql/sources/raw.yml": _ORDERS,
                "sql/sources/nested/probe.yml": _PROBE,
                "sql/sources/shop/landing/shop.yml": _SHOP_LOAD,
            },
            expected_nodes=(
                "load:shop",
                "model:probed_orders",
                "source:nested_probe",
                "source:raw_orders",
                "source:shop__orders",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_source_and_a_load_in_folders_when_compiling_then_they_are_nodes(
    test_case: NestedSourceFilesListedTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files={
            "sqlbuild_project.toml": _PROJECT_TOML,
            "sql/models/probed_orders.sql": _PROBE_MODEL,
            **test_case.source_files,
        },
    )

    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )
    listed: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "dag", "--json"), project_dir=project_dir
    )

    output: str = compiled.stdout + compiled.stderr
    assert compiled.returncode == 0, output
    assert "0 errors" in output, output
    assert listed.returncode == 0, listed.stdout + listed.stderr
    nodes: list[dict[str, Any]] = json.loads(listed.stdout)["nodes"]
    assert tuple(sorted(node["id"] for node in nodes)) == test_case.expected_nodes


@pytest.mark.parametrize(
    "test_case",
    [
        NestedSourceFilesTestCase(
            description="a broken file in a folder fails naming its path",
            source_files={
                "sql/sources/nested/probe.yml": _PROBE,
                "sql/sources/nested/broken.yml": "sources: [\n",
            },
            expected_fragment="sql/sources/nested/broken.yml",
        ),
        NestedSourceFilesTestCase(
            description="a source named in two folders is a duplicate",
            source_files={
                "sql/sources/nested/probe.yml": _PROBE,
                "sql/sources/other/probe.yml": _PROBE,
            },
            expected_fragment="sql/sources/nested/probe.yml and sql/sources/other/probe.yml",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_bad_source_file_in_a_folder_when_compiling_then_it_fails_naming_it(
    test_case: NestedSourceFilesTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files={
            "sqlbuild_project.toml": _PROJECT_TOML,
            "sql/models/probed_orders.sql": _PROBE_MODEL,
            **test_case.source_files,
        },
    )

    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )

    output: str = compiled.stdout + compiled.stderr
    assert compiled.returncode == 1, output
    assert test_case.expected_fragment in output, output
