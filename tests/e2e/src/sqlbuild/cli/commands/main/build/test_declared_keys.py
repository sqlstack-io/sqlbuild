"""E2E tests for the audits and nullability a model's declared keys add to its build."""

from __future__ import annotations

import re
import subprocess
from pathlib import Path
from textwrap import dedent

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DeclaredKeyNullabilityE2ETestCase,
    DeclaredKeysBuildE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

PROJECT_TOML: str = (
    dedent(
        """
        name = "declared_keys_project"
        adapter = "duckdb"

        [connection]
        database = "declared_keys.duckdb"

        [rules]
        select = []
        """
    ).strip()
    + "\n"
)
CLEAN_CUSTOMERS: str = "('eu', 1), ('eu', 2), ('us', 1)"
CLEAN_ORDERS: str = "(1, 'eu', 1), (2, NULL, 9), (3, 'us', 1)"


def _key_project(tmp_path: Path, customer_rows: str, order_rows: str) -> Path:
    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="declared_keys_project",
        repo_files={
            "sqlbuild_project.toml": PROJECT_TOML,
            "sql/models/customers.sql": dedent(
                f"""
                MODEL (description "Customers per region.",
                  materialized table,
                  columns (
                    region (type VARCHAR),
                    customer_id (type INTEGER),
                  ),
                  keys (primary [region, customer_id]),
                );

                SELECT * FROM (VALUES {customer_rows}) AS t(region, customer_id)
                """
            ).strip()
            + "\n",
            "sql/models/orders.sql": dedent(
                f"""
                MODEL (description "Orders with their customer.",
                  materialized table,
                  columns (
                    order_id (type INTEGER, key primary, audits [unique (severity warn)]),
                    region (type VARCHAR),
                    customer_id (type INTEGER),
                  ),
                  keys (foreign [
                    (columns [region, customer_id], to __ref("customers"), fields [region, customer_id]),
                  ]),
                );

                SELECT * FROM (VALUES {order_rows}) AS t(order_id, region, customer_id)
                """
            ).strip()
            + "\n",
        },
    )


@pytest.mark.parametrize(
    "test_case",
    [
        DeclaredKeysBuildE2ETestCase(
            description="clean keys pass, and a foreign key with a NULL column is not checked",
            customer_rows=CLEAN_CUSTOMERS,
            order_rows=CLEAN_ORDERS,
            expected_exit_code=0,
            expected_failed_audits=(),
            expected_order_key_audit_runs=1,
        ),
        DeclaredKeysBuildE2ETestCase(
            description="a duplicate composite primary key fails the build",
            customer_rows=f"{CLEAN_CUSTOMERS}, ('eu', 1)",
            order_rows=CLEAN_ORDERS,
            expected_exit_code=1,
            expected_failed_audits=("unique_combination",),
            expected_order_key_audit_runs=0,
        ),
        DeclaredKeysBuildE2ETestCase(
            description="an orphaned composite foreign key fails the build",
            customer_rows=CLEAN_CUSTOMERS,
            order_rows=f"{CLEAN_ORDERS}, (4, 'us', 7)",
            expected_exit_code=1,
            expected_failed_audits=("relationships_combination",),
            expected_order_key_audit_runs=1,
        ),
        DeclaredKeysBuildE2ETestCase(
            description="an authored warn audit backing the key runs once at error severity",
            customer_rows=CLEAN_CUSTOMERS,
            order_rows=f"{CLEAN_ORDERS}, (3, 'eu', 2)",
            expected_exit_code=1,
            expected_failed_audits=("unique (order_id)",),
            expected_order_key_audit_runs=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_declared_keys_when_building_then_key_audits_gate_promotion(
    test_case: DeclaredKeysBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = _key_project(tmp_path, test_case.customer_rows, test_case.order_rows)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )

    failed: list[str] = re.findall(r"^\s+audit\s+(.+?)\s+FAIL\b", result.stdout, re.MULTILINE)
    runs: dict[str, int] = {
        audit: len(re.findall(rf"^\s+audit\s+{re.escape(audit)}\s", result.stdout, re.MULTILINE))
        for audit in ("unique (order_id)", "not_null (order_id)")
    }
    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert tuple(failed) == test_case.expected_failed_audits
    assert set(runs.values()) == {test_case.expected_order_key_audit_runs}


@pytest.mark.parametrize(
    "test_case",
    [
        DeclaredKeyNullabilityE2ETestCase(
            description="a primary key column is non-null, so nullable output fails compile",
            column_metadata="type INTEGER, key primary",
            expected_fragment="error[K004]: column 'order_id' is declared non-null",
        ),
        DeclaredKeyNullabilityE2ETestCase(
            description="a primary key column cannot be declared nullable",
            column_metadata="type INTEGER, key primary, nullable true",
            expected_fragment="cannot set nullable = true and key primary",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_primary_key_column_when_compiling_then_it_is_not_nullable(
    test_case: DeclaredKeyNullabilityE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="declared_keys_project",
        repo_files={
            "sqlbuild_project.toml": PROJECT_TOML,
            "sql/models/orders.sql": dedent(
                f"""
                MODEL (description "Orders.",
                  materialized table,
                  columns (
                    order_id ({test_case.column_metadata}),
                  ),
                );

                SELECT CAST(NULL AS INTEGER) AS order_id
                """
            ).strip()
            + "\n",
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"),
        project_dir=project_dir,
    )

    assert result.returncode != 0
    assert test_case.expected_fragment in result.stdout + result.stderr


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
