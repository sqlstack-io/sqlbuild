"""A snapshot's validity columns across builds: names, schema changes and version intervals."""

from __future__ import annotations

import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    SnapshotNextVersionTestCase,
    SnapshotValidityColumnsTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    query_duckdb,
    run_sqb,
    snapshot_next_version_model_files,
    snapshot_versions_sql,
    stringify_warehouse_rows,
)

_PROJECT_TOML: str = (
    'name = "customers"\nadapter = "duckdb"\n[connection]\ndatabase = "customers.duckdb"\n'
)
_CUSTOMERS_SQL: str = (
    "MODEL (description 'Customers.', materialized table);\n\n"
    "SELECT 1 AS customer_id, 'basic' AS plan, "
    "CAST('2026-01-01 00:00:00' AS TIMESTAMP) AS updated_at\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnapshotValidityColumnsTestCase(
            description="default validity columns",
            validity_config="",
            expected_columns=("customer_id", "plan", "updated_at", "valid_from", "valid_to"),
        ),
        SnapshotValidityColumnsTestCase(
            description="renamed validity columns",
            validity_config="  valid_from_column effective_from,\n  valid_to_column effective_to,\n",
            expected_columns=(
                "customer_id",
                "plan",
                "updated_at",
                "effective_from",
                "effective_to",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_built_snapshot_when_building_again_then_validity_columns_are_not_schema_changes(
    test_case: SnapshotValidityColumnsTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="customers_project",
        repo_files={
            "sqlbuild_project.toml": _PROJECT_TOML,
            "sql/models/customers.sql": _CUSTOMERS_SQL,
            "sql/models/customer_history.sql": (
                "MODEL (\n  description 'Customer history.',\n  materialized snapshot,\n"
                "  unique_key [customer_id],\n  snapshot_strategy timestamp,\n"
                f"  updated_at updated_at,\n{test_case.validity_config});\n\n"
                'SELECT customer_id, plan, updated_at FROM __ref("customers")\n'
            ),
        },
    )

    first: subprocess.CompletedProcess[str] = run_sqb(project_dir=project_dir, command=("build",))
    second: subprocess.CompletedProcess[str] = run_sqb(
        project_dir=project_dir, command=("--no-color", "build")
    )
    built_columns: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "customers.duckdb",
        sql=(
            "SELECT column_name FROM information_schema.columns "
            "WHERE table_name = 'customer_history' ORDER BY ordinal_position"
        ),
    )

    assert first.returncode == 0, f"{test_case.description}: {first.stdout}{first.stderr}"
    assert second.returncode == 0, f"{test_case.description}: {second.stdout}{second.stderr}"
    assert "Schema changed" not in second.stdout, f"{test_case.description}: {second.stdout}"
    assert "(removed)" not in second.stdout, f"{test_case.description}: {second.stdout}"
    assert tuple(row[0] for row in built_columns) == test_case.expected_columns, (
        test_case.description
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SnapshotNextVersionTestCase(
            description="timestamp snapshot from the run time closes and opens at updated_at",
            model="plans_from_run_time",
            expected_versions=("2", "1", "1", "2026-01-02"),
        ),
        SnapshotNextVersionTestCase(
            description="check snapshot from updated_at closes and opens at the run time",
            model="plans_checked",
            expected_versions=("2", "1", "1", "2026-01-01"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snapshot_starting_away_from_default_when_a_key_changes_then_next_version_follows_on(
    test_case: SnapshotNextVersionTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="plans_project",
        repo_files={
            "sqlbuild_project.toml": _PROJECT_TOML,
            **snapshot_next_version_model_files(plan="basic", updated_at="2026-01-01 00:00:00"),
        },
    )

    first: subprocess.CompletedProcess[str] = run_sqb(
        project_dir=project_dir, command=("--no-color", "build")
    )
    (project_dir / "sql" / "models" / "plans.sql").write_text(
        snapshot_next_version_model_files(plan="pro", updated_at="2026-01-02 00:00:00")[
            "sql/models/plans.sql"
        ],
        encoding="utf-8",
    )
    second: subprocess.CompletedProcess[str] = run_sqb(
        project_dir=project_dir, command=("--no-color", "build")
    )

    assert (first.returncode, second.returncode) == (0, 0), (
        first.stdout + first.stderr + second.stdout + second.stderr
    )
    assert stringify_warehouse_rows(
        tuple(
            tuple(row)
            for row in query_duckdb(
                db_path=project_dir / "customers.duckdb",
                sql=snapshot_versions_sql(test_case.model),
            )
        )
    ) == (test_case.expected_versions,)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
