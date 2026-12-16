"""Real-CLI coverage of a singular audit over independent tables gating what is built from both."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    CrossTableAuditGateE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/cross_table_audit_gates"
_DATABASE: str = "shop.duckdb"
_ALL_TABLES: frozenset[str] = frozenset(
    {"orders", "customers", "order_summary", "customer_ltv", "ltv_report"}
)


def _project(*, tmp_path: Path, audit_severity: str, unknown_customer_id: int) -> Path:
    files: dict[str, str] = {
        str(path.relative_to(_FIXTURE)): path.read_text(encoding="utf-8")
        for path in sorted(_FIXTURE.glob("sql/**/*.sql"))
    }
    files["sql/models/orders.sql"] = files["sql/models/orders.sql"].replace(
        "99", str(unknown_customer_id)
    )
    audit: str = "sql/audits/singular/orders_have_customers.sql"
    files[audit] = files[audit].replace("severity error", f"severity {audit_severity}")
    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="cross_table_audit_gates",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "cross_table_audit_gates"\nadapter = "duckdb"\n\n'
                f'[connection]\ndatabase = "{_DATABASE}"\n'
            ),
            **files,
        },
    )


@pytest.mark.parametrize(
    "test_case",
    [
        CrossTableAuditGateE2ETestCase(
            description="a failing error audit holds back only what is built from both tables",
            audit_severity="error",
            unknown_customer_id=99,
            expected_exit_code=1,
            expected_tables=frozenset({"orders", "customers", "order_summary"}),
            expected_output_fragments=(
                "customer_ltv",
                "audit orders_have_customers failed",
                "orders_have_customers",
            ),
        ),
        CrossTableAuditGateE2ETestCase(
            description="a failing warn audit holds nothing back",
            audit_severity="warn",
            unknown_customer_id=99,
            expected_exit_code=0,
            expected_tables=_ALL_TABLES,
            expected_output_fragments=("orders_have_customers",),
        ),
        CrossTableAuditGateE2ETestCase(
            description="a passing audit lets every table publish",
            audit_severity="error",
            unknown_customer_id=10,
            expected_exit_code=0,
            expected_tables=_ALL_TABLES,
            expected_output_fragments=("Completed successfully",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_audit_over_independent_tables_when_building_then_it_gates_their_common_descendants(
    test_case: CrossTableAuditGateE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = _project(
        tmp_path=tmp_path,
        audit_severity=test_case.audit_severity,
        unknown_customer_id=test_case.unknown_customer_id,
    )

    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    output: str = built.stdout + built.stderr
    tables: frozenset[str] = frozenset(
        row[0]
        for row in query_duckdb(
            db_path=project_dir / _DATABASE,
            sql=(
                "SELECT table_name FROM information_schema.tables"
                " WHERE table_schema = 'main' AND table_name NOT LIKE '\\_sqlbuild\\_%' ESCAPE '\\'"
            ),
        )
    )
    assert (built.returncode, tables) == (
        test_case.expected_exit_code,
        test_case.expected_tables,
    ), output
    assert all(fragment in output for fragment in test_case.expected_output_fragments), output


def test_given_an_audit_over_independent_tables_when_planning_then_the_plan_shows_what_it_gates(
    tmp_path: Path,
) -> None:
    project_dir: Path = _project(tmp_path=tmp_path, audit_severity="error", unknown_customer_id=99)

    text: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan"), project_dir=project_dir
    )
    as_json: subprocess.CompletedProcess[str] = run_sqb(
        command=("plan", "--json"), project_dir=project_dir
    )

    assert "orders_have_customers  gates customer_ltv, ltv_report" in text.stdout, (
        text.stdout + text.stderr
    )
    assert json.loads(as_json.stdout)["audit_gates"] == {
        "orders_have_customers": ["customer_ltv", "ltv_report"]
    }, as_json.stdout + as_json.stderr
