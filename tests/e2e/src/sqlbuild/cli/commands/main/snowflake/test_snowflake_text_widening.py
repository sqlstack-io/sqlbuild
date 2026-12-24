"""Real-warehouse e2e: shorter text appends to a Snowflake incremental as no type change."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.snowflake._test_types import (
    TextWideningE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.snowflake.helpers import (
    build_snowflake_project_toml,
    cleanup_snowflake_schema,
    fetch_snowflake_rows,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import build_unique_schema_name

_TYPE_KEPT: str = "preserved existing target type"
_MODEL: str = (
    "MODEL (description 'Tiers.', materialized incremental, incremental_strategy append);\n\n"
    "SELECT CAST('{tier}' AS {column_type}) AS tier\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        TextWideningE2ETestCase(
            description="a shorter text delta appends",
            first_type="VARCHAR(30)",
            second_type="VARCHAR(29)",
            expected_return_code=0,
            expected_fragment="",
            expected_type_kept=False,
            expected_rows=(("Gold",), ("Platinum",)),
        ),
        TextWideningE2ETestCase(
            description="a longer text delta is a type change that keeps the stored type",
            first_type="VARCHAR(30)",
            second_type="VARCHAR(31)",
            expected_return_code=0,
            expected_fragment="",
            expected_type_kept=True,
            expected_rows=(("Gold",), ("Platinum",)),
        ),
        TextWideningE2ETestCase(
            description="a longer text delta whose values do not fit fails without cutting them",
            first_type="VARCHAR(5)",
            second_type="VARCHAR(8)",
            expected_return_code=1,
            expected_fragment="is too long and would be truncated",
            expected_type_kept=False,
            expected_rows=(("Gold",),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_incremental_text_when_the_delta_length_changes_on_snowflake_then_only_longer_changes_type(
    tmp_path: Path, test_case: TextWideningE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_text_widening")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_text_widening",
        repo_files={
            "sqlbuild_project.toml": build_snowflake_project_toml(
                project_name="snowflake_text_widening", schema_name=schema_name
            ),
            "sql/models/tiers.sql": _MODEL.format(tier="Gold", column_type=test_case.first_type),
        },
    )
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

        assert second.returncode == test_case.expected_return_code, second.stdout + second.stderr
        assert test_case.expected_fragment in second.stdout + second.stderr, (
            second.stdout + second.stderr
        )
        assert (_TYPE_KEPT in second.stdout + second.stderr) is test_case.expected_type_kept, (
            second.stdout + second.stderr
        )
        assert (
            fetch_snowflake_rows(
                schema_name=schema_name,
                sql=f"SELECT tier FROM {relation_name(schema_name=schema_name, name='TIERS')} "
                "ORDER BY tier",
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_snowflake_schema(schema_name=schema_name)
