"""E2E tests that a Python node's `targets` must name targets the project defines."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    PythonNodeTargetsTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

PROJECT_TOML: str = (
    'name = "node_targets"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
    '[connection]\ndatabase = "node_targets.duckdb"\n\n'
    '[targets.dev]\nschema = "main"\n\n[targets.prod]\nschema = "main"\n'
)
SOURCES_YML: str = (
    "sources:\n  - name: crm_contacts\n    description: Contacts.\n"
    "    columns:\n      - name: id\n        type: BIGINT\n"
)


ASSET_ON: str = (
    "from sqlbuild.assets import asset\n\n\n"
    "@asset(targets={targets})\n"
    "def push_to_crm(ctx):\n"
    '    """Push contacts to the CRM."""\n'
    '    return ctx.result(payload={{"n": 1}})\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        PythonNodeTargetsTestCase(
            description="an asset on targets the project defines compiles",
            path="python/nodes/crm/asset.py",
            source=ASSET_ON.format(targets='["prod"]'),
            expected_exit_code=0,
            expected_fragments=(),
        ),
        PythonNodeTargetsTestCase(
            description="an asset naming a target the project lacks is refused, naming both",
            path="python/nodes/crm/asset.py",
            source=ASSET_ON.format(targets='["dev", "prd"]'),
            expected_exit_code=1,
            expected_fragments=(
                "python/nodes/crm/asset.py: @asset 'push_to_crm' lists target 'prd', which the "
                "project doesn't define; its targets are dev, prod",
            ),
        ),
        PythonNodeTargetsTestCase(
            description="a bare target name is refused before it reads as letters",
            path="python/nodes/crm/asset.py",
            source=ASSET_ON.format(targets='"prod"'),
            expected_exit_code=1,
            expected_fragments=('targets takes a list of target names, such as targets=["prod"]',),
        ),
        PythonNodeTargetsTestCase(
            description="a loader naming a target the project lacks is refused",
            path="python/nodes/crm/loader.py",
            source=(
                "from sqlbuild.loaders import loader\n\n\n"
                '@loader(targets=["staging"], write_strategy="replace")\n'
                "def crm_events(ctx):\n"
                '    """Load CRM events."""\n'
                '    return [{"id": 1}]\n'
            ),
            expected_exit_code=1,
            expected_fragments=("@loader 'crm_events' lists target 'staging'",),
        ),
        PythonNodeTargetsTestCase(
            description="a check naming a target the project lacks is refused",
            path="python/nodes/crm/checks.py",
            source=(
                "from sqlbuild.checks import check\n"
                "from sqlbuild.refs import source\n\n\n"
                '@check(depends_on=source("crm_contacts"), targets=["qa"])\n'
                "def contacts_present(ctx):\n"
                '    """Contacts arrived."""\n'
                "    return True\n"
            ),
            expected_exit_code=1,
            expected_fragments=("@check 'contacts_present' lists target 'qa'",),
        ),
        PythonNodeTargetsTestCase(
            description="a discover function naming a target the project lacks is refused",
            path="python/nodes/crm/discover.py",
            source=(
                "from sqlbuild.discovery import Discovered, discover\n\n\n"
                '@discover(targets=["uat"])\n'
                "def crm_segments():\n"
                '    """The CRM segments."""\n'
                "    return Discovered(items=())\n"
            ),
            expected_exit_code=1,
            expected_fragments=("@discover 'crm_segments' lists target 'uat'",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_python_node_targets_when_compiling_then_unknown_target_names_are_refused(
    tmp_path: Path, test_case: PythonNodeTargetsTestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="node_targets",
        repo_files={
            "sqlbuild_project.toml": PROJECT_TOML,
            "sql/sources/crm.yml": SOURCES_YML,
            test_case.path: test_case.source,
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
