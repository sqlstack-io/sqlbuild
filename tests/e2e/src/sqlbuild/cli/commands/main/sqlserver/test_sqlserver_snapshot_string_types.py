"""Real-warehouse e2e: a SQL Server snapshot refuses text its column cannot hold."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    SqlServerSnapshotStringTypeE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_MODEL: str = (
    "MODEL (description 'Customer status history.', materialized snapshot,\n"
    "  unique_key [customer_id], snapshot_strategy check, check_columns [status]);\n\n"
    "SELECT 1 AS customer_id, CAST('{status}' AS {column_type}) AS status\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerSnapshotStringTypeE2ETestCase(
            description="an nvarchar into a varchar column is refused",
            first_type="VARCHAR(20)",
            second_type="NVARCHAR(20)",
            expected_return_code=1,
            expected_fragment="snapshot schema change does not support type changes: status",
        ),
        SqlServerSnapshotStringTypeE2ETestCase(
            description="a shorter varchar into a varchar column is applied",
            first_type="VARCHAR(20)",
            second_type="VARCHAR(10)",
            expected_return_code=0,
            expected_fragment="Completed successfully",
        ),
        SqlServerSnapshotStringTypeE2ETestCase(
            description="a longer varchar into a varchar column is refused",
            first_type="VARCHAR(20)",
            second_type="VARCHAR(40)",
            expected_return_code=1,
            expected_fragment="snapshot schema change does not support type changes: status",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snapshot_string_column_when_its_type_changes_then_wider_text_is_refused(
    tmp_path: Path,
    test_case: SqlServerSnapshotStringTypeE2ETestCase,
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_snapshot_strings")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="sqlserver_snapshot_strings",
        repo_files={
            "sqlbuild_project.toml": build_sqlserver_project_toml(
                project_name="sqlserver_snapshot_strings", schema_name=schema_name, config=config
            ),
            "sql/models/customer_status.sql": _MODEL.format(
                status="active", column_type=test_case.first_type
            ),
        },
    )
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        _ = (project_dir / "sql" / "models" / "customer_status.sql").write_text(
            _MODEL.format(status="churned", column_type=test_case.second_type), encoding="utf-8"
        )

        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert second.returncode == test_case.expected_return_code, second.stdout + second.stderr
        assert test_case.expected_fragment in second.stdout + second.stderr
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)
