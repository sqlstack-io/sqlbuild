"""E2E tests for the audits and nullability a model's declared keys add to its build."""

from __future__ import annotations

import re
import subprocess
from pathlib import Path
from textwrap import dedent

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DeclaredKeyCompileErrorE2ETestCase,
    DeclaredKeysBuildE2ETestCase,
    ModelKeyAuditNamesE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    CLEAN_ORDER_KEY_CUSTOMERS,
    CLEAN_ORDER_KEY_ORDERS,
    DECLARED_KEYS_PROJECT_TOML,
    declared_keys_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        DeclaredKeysBuildE2ETestCase(
            description="clean keys pass, and a foreign key with a NULL column is not checked",
            customer_rows=CLEAN_ORDER_KEY_CUSTOMERS,
            order_rows=CLEAN_ORDER_KEY_ORDERS,
            expected_exit_code=0,
            expected_failed_audits=(),
            expected_order_key_audit_runs=1,
        ),
        DeclaredKeysBuildE2ETestCase(
            description="a duplicate composite primary key fails the build",
            customer_rows=f"{CLEAN_ORDER_KEY_CUSTOMERS}, ('eu', 1)",
            order_rows=CLEAN_ORDER_KEY_ORDERS,
            expected_exit_code=1,
            expected_failed_audits=("unique__region__customer_id",),
            expected_order_key_audit_runs=0,
        ),
        DeclaredKeysBuildE2ETestCase(
            description="an orphaned composite foreign key fails the build",
            customer_rows=CLEAN_ORDER_KEY_CUSTOMERS,
            order_rows=f"{CLEAN_ORDER_KEY_ORDERS}, (4, 'us', 7)",
            expected_exit_code=1,
            expected_failed_audits=("relationships__region__customer_id__customers",),
            expected_order_key_audit_runs=1,
        ),
        DeclaredKeysBuildE2ETestCase(
            description="an authored warn audit backing the key runs once at error severity",
            customer_rows=CLEAN_ORDER_KEY_CUSTOMERS,
            order_rows=f"{CLEAN_ORDER_KEY_ORDERS}, (3, 'eu', 2)",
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
    project_dir: Path = declared_keys_project(
        tmp_path, test_case.customer_rows, test_case.order_rows
    )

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
        DeclaredKeyCompileErrorE2ETestCase(
            description="a primary key column is non-null, so nullable output fails compile",
            model_settings="",
            column_metadata="type INTEGER, key primary",
            expected_fragment="error[K004]: column 'order_id' is declared non-null",
        ),
        DeclaredKeyCompileErrorE2ETestCase(
            description="a primary key column cannot be declared nullable",
            model_settings="",
            column_metadata="type INTEGER, key primary, nullable true",
            expected_fragment="cannot set nullable = true and key primary",
        ),
        DeclaredKeyCompileErrorE2ETestCase(
            description="a primary key column cannot come from the bound schema",
            model_settings="model_schema order_shape,",
            column_metadata="key primary",
            expected_fragment="primary key column 'order_id' comes from schema 'order_shape'",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_primary_key_column_when_compiling_then_compile_fails(
    test_case: DeclaredKeyCompileErrorE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="declared_keys_project",
        repo_files={
            "sqlbuild_project.toml": DECLARED_KEYS_PROJECT_TOML,
            "sql/schemas/order_shape.sql": "SCHEMA (name order_shape, columns (order_id (type INTEGER)));\n",
            "sql/models/orders.sql": dedent(
                f"""
                MODEL (description "Orders.",
                  materialized table,
                  {test_case.model_settings}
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


@pytest.mark.parametrize(
    "test_case",
    [
        ModelKeyAuditNamesE2ETestCase(
            description="a duplicate on the authored key fails that audit, by its own name",
            order_rows="('eu', 1, 1), ('us', 1, 1)",
            expected_failed_audits=("unique__order_id__line_no",),
        ),
        ModelKeyAuditNamesE2ETestCase(
            description="a duplicate on the declared key fails the key's audit, by its own name",
            order_rows="('eu', 1, 1), ('eu', 1, 2)",
            expected_failed_audits=("unique__region__order_id",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_two_model_level_unique_audits_when_building_then_each_keeps_its_own_name_and_sql(
    test_case: ModelKeyAuditNamesE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="declared_keys_project",
        repo_files={
            "sqlbuild_project.toml": DECLARED_KEYS_PROJECT_TOML,
            "sql/models/orders.sql": dedent(
                f"""
                MODEL (description "Order lines.",
                  materialized table,
                  columns (
                    region (type VARCHAR),
                    order_id (type INTEGER),
                    line_no (type INTEGER),
                  ),
                  keys (primary [region, order_id]),
                  audits [unique (columns [order_id, line_no])],
                );

                SELECT * FROM (VALUES {test_case.order_rows}) AS t(region, order_id, line_no)
                """
            ).strip()
            + "\n",
        },
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )

    failed: list[str] = re.findall(r"^\s+audit\s+(.+?)\s+FAIL\b", result.stdout, re.MULTILINE)
    compiled: Path = project_dir / "target/compiled/sql/audits/generic/orders"
    assert result.returncode == 1, result.stdout + result.stderr
    assert tuple(failed) == test_case.expected_failed_audits
    assert "GROUP BY region, order_id" in (compiled / "unique__region__order_id.sql").read_text()
    assert "GROUP BY order_id, line_no" in (compiled / "unique__order_id__line_no.sql").read_text()


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
