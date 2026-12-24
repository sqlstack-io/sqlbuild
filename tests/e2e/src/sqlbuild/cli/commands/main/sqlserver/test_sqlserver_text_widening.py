"""Real-warehouse e2e: shorter text appends to a SQL Server incremental as no type change."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    TextWideningE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    fetch_sqlserver_rows,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_TYPE_KEPT: str = "preserved existing target type"
_MODEL: str = (
    "MODEL (description 'Tiers.', materialized incremental, incremental_strategy append);\n\n"
    "SELECT CAST(N'{tier}' AS {column_type}) AS tier\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        TextWideningE2ETestCase(
            description="a shorter text delta appends",
            second_type="VARCHAR(29)",
            expected_type_kept=False,
            expected_rows=(("Gold",), ("Platinum",)),
        ),
        TextWideningE2ETestCase(
            description="a longer text delta is a type change that keeps the stored type",
            second_type="VARCHAR(31)",
            expected_type_kept=True,
            expected_rows=(("Gold",), ("Platinum",)),
        ),
        TextWideningE2ETestCase(
            description="a national text delta is a type change that keeps the stored type",
            second_type="NVARCHAR(29)",
            expected_type_kept=True,
            expected_rows=(("Gold",), ("Platinum",)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_incremental_text_when_the_delta_type_changes_on_sqlserver_then_only_wider_changes_type(
    tmp_path: Path, test_case: TextWideningE2ETestCase
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqb_text_widening")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="sqlserver_text_widening",
        repo_files={
            "sqlbuild_project.toml": build_sqlserver_project_toml(
                project_name="sqlserver_text_widening", schema_name=schema_name, config=config
            ),
            "sql/models/tiers.sql": _MODEL.format(tier="Gold", column_type="VARCHAR(30)"),
        },
    )
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        _ = (project_dir / "sql" / "models" / "tiers.sql").write_text(
            _MODEL.format(tier="Platinum", column_type=test_case.second_type), encoding="utf-8"
        )

        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert second.returncode == 0, second.stdout + second.stderr
        assert (_TYPE_KEPT in second.stdout + second.stderr) is test_case.expected_type_kept, (
            second.stdout + second.stderr
        )
        assert (
            fetch_sqlserver_rows(
                sql=f"SELECT tier FROM {relation_name(schema_name=schema_name, name='tiers')} "
                "ORDER BY tier",
                config=config,
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)
