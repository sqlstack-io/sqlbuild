"""Real-CLI coverage of a singular audit over independent tables gating what is built from both."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    CrossTableAuditGateE2ETestCase,
    CrossTableAuditPlanE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    CROSS_TABLE_AUDIT_DATABASE,
    prepare_cross_table_audit_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import query_duckdb, run_sqb

_ALL_TABLES: frozenset[str] = frozenset(
    {"orders", "customers", "order_summary", "customer_ltv", "ltv_report"}
)
_GATE_LINE: str = "orders_have_customers  gates customer_ltv, ltv_report"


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
    project_dir: Path = prepare_cross_table_audit_project(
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
            db_path=project_dir / CROSS_TABLE_AUDIT_DATABASE,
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


@pytest.mark.parametrize(
    "test_case",
    [
        CrossTableAuditPlanE2ETestCase(
            description="the plan shows the models an error audit gates",
            plan_options=(),
            expected_gate_shown=True,
            expected_json_gates={"orders_have_customers": ["customer_ltv", "ltv_report"]},
        ),
        CrossTableAuditPlanE2ETestCase(
            description="an audit whose failures are ignored gates nothing",
            plan_options=("--ignore-audit-failures",),
            expected_gate_shown=False,
            expected_json_gates={},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_audit_over_independent_tables_when_planning_then_the_plan_shows_what_it_gates(
    test_case: CrossTableAuditPlanE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_cross_table_audit_project(
        tmp_path=tmp_path, audit_severity="error", unknown_customer_id=99
    )

    text: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", *test_case.plan_options), project_dir=project_dir
    )
    as_json: subprocess.CompletedProcess[str] = run_sqb(
        command=("plan", "--json", *test_case.plan_options), project_dir=project_dir
    )

    assert (_GATE_LINE in text.stdout) is test_case.expected_gate_shown, text.stdout + text.stderr
    assert json.loads(as_json.stdout)["audit_gates"] == test_case.expected_json_gates, (
        as_json.stdout + as_json.stderr
    )
