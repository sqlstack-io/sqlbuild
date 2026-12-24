"""Real-warehouse e2e: a ClickHouse snapshot refuses a string column that can now hold NULL."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseSnapshotStringTypeE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    build_clickhouse_project_toml,
    build_unique_schema_name,
    cleanup_clickhouse_schema,
    create_clickhouse_schema,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_MODEL: str = (
    "MODEL (description 'Customer status history.', materialized snapshot,\n"
    "  unique_key [customer_id], snapshot_strategy check, check_columns [status]);\n\n"
    "SELECT toInt64(1) AS customer_id, CAST('{status}' AS {column_type}) AS status\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseSnapshotStringTypeE2ETestCase(
            description="a nullable string into a non-nullable string column is refused",
            first_type="String",
            second_type="Nullable(String)",
            expected_return_code=1,
            expected_fragment="snapshot schema change does not support type changes: status",
        ),
        ClickHouseSnapshotStringTypeE2ETestCase(
            description="a non-nullable string into a nullable string column is applied",
            first_type="Nullable(String)",
            second_type="String",
            expected_return_code=0,
            expected_fragment="Completed successfully",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snapshot_string_column_when_its_type_changes_then_wider_values_are_refused(
    tmp_path: Path,
    test_case: ClickHouseSnapshotStringTypeE2ETestCase,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqb_snapshot_strings")
    config: dict[str, object] = clickhouse_e2e_config
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="clickhouse_snapshot_strings",
        repo_files={
            "sqlbuild_project.toml": build_clickhouse_project_toml(
                project_name="clickhouse_snapshot_strings", schema_name=schema_name, config=config
            ),
            "sql/models/customer_status.sql": _MODEL.format(
                status="active", column_type=test_case.first_type
            ),
        },
    )
    create_clickhouse_schema(config=config, schema_name=schema_name)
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
        cleanup_clickhouse_schema(config=config, schema_name=schema_name)
