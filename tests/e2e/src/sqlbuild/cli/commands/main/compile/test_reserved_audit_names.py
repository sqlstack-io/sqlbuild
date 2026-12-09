"""E2E tests for project generic audits that reuse a built-in audit's name."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    ReservedAuditNameJsonTestCase,
    ReservedAuditNameTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

PROJECT_TOML: str = (
    'name = "reserved_audits"\nadapter = "duckdb"\n\n'
    '[connection]\ndatabase = "reserved_audits.duckdb"\n\n[rules]\nselect = []\n'
)
GENERIC_AUDIT: str = "AUDIT ();\n\nSELECT @column FROM @relation WHERE @column < 0\n"


@pytest.mark.parametrize(
    "test_case",
    [
        ReservedAuditNameTestCase(
            description="a project-wide audit named unique is refused",
            audit_path="sql/audits/generic/unique.sql",
            expected_exit_code=1,
            expected_fragments=(
                "error[P003]",
                "sql/audits/generic/unique.sql defines generic audit 'unique'",
                "rename",
            ),
        ),
        ReservedAuditNameTestCase(
            description="a project-wide audit named not_null is refused",
            audit_path="sql/audits/generic/not_null.sql",
            expected_exit_code=1,
            expected_fragments=(
                "error[P003]",
                "sql/audits/generic/not_null.sql defines generic audit 'not_null'",
                "rename",
            ),
        ),
        ReservedAuditNameTestCase(
            description="a project-wide audit named accepted_values is refused",
            audit_path="sql/audits/generic/accepted_values.sql",
            expected_exit_code=1,
            expected_fragments=(
                "error[P003]",
                "sql/audits/generic/accepted_values.sql defines generic audit 'accepted_values'",
                "rename",
            ),
        ),
        ReservedAuditNameTestCase(
            description="a project-wide audit named relationships is refused",
            audit_path="sql/audits/generic/relationships.sql",
            expected_exit_code=1,
            expected_fragments=(
                "error[P003]",
                "sql/audits/generic/relationships.sql defines generic audit 'relationships'",
                "rename",
            ),
        ),
        ReservedAuditNameTestCase(
            description="a folder-local audit with a built-in name is refused",
            audit_path="sql/models/marts/_sqlbuild/_audits/generic/not_null.sql",
            expected_exit_code=1,
            expected_fragments=(
                "error[P003]",
                "sql/models/marts/_sqlbuild/_audits/generic/not_null.sql defines generic audit "
                "'not_null'",
            ),
        ),
        ReservedAuditNameTestCase(
            description="an audit with its own name compiles",
            audit_path="sql/audits/generic/non_negative.sql",
            expected_exit_code=0,
            expected_fragments=("Project compiled",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_generic_audit_named_like_a_built_in_when_compiling_then_compile_fails(
    test_case: ReservedAuditNameTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="reserved_audits",
        repo_files={
            "sqlbuild_project.toml": PROJECT_TOML,
            test_case.audit_path: GENERIC_AUDIT,
            "sql/models/orders.sql": (
                'MODEL (description "Orders.",\n'
                "  columns (amount (type INTEGER, audits [non_negative])),\n"
                ");\n\nSELECT 1 AS amount\n"
            ),
            "sql/audits/generic/non_negative.sql": GENERIC_AUDIT,
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"),
        project_dir=project_dir,
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert "overrides built-in audit" not in output


@pytest.mark.parametrize(
    "test_case",
    [
        ReservedAuditNameJsonTestCase(
            description="a project-wide audit's diagnostic names its file",
            audit_path="sql/audits/generic/unique.sql",
            expected_path="sql/audits/generic/unique.sql",
        ),
        ReservedAuditNameJsonTestCase(
            description="a folder-local audit's diagnostic names its file",
            audit_path="sql/models/marts/_sqlbuild/_audits/generic/not_null.sql",
            expected_path="sql/models/marts/_sqlbuild/_audits/generic/not_null.sql",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_generic_audit_named_like_a_built_in_when_compiling_json_then_diagnostic_has_path(
    test_case: ReservedAuditNameJsonTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="reserved_audits",
        repo_files={
            "sqlbuild_project.toml": PROJECT_TOML,
            test_case.audit_path: GENERIC_AUDIT,
            "sql/models/orders.sql": 'MODEL (description "Orders.");\n\nSELECT 1 AS amount\n',
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile", "--json"),
        project_dir=project_dir,
    )

    report: dict[str, Any] = json.loads(result.stdout)
    diagnostic: dict[str, Any] = report["diagnostics"][0]
    assert result.returncode == 1, result.stdout + result.stderr
    assert (diagnostic["code"], diagnostic.get("path")) == ("P003", test_case.expected_path)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
