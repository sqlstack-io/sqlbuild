"""Real-warehouse e2e: SQL Server incrementals append text that fits and never cut or mangle it."""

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
    "MODEL (description 'Tiers.', materialized incremental, incremental_strategy append"
    "{declaration});\n\n"
    "SELECT CAST(N'{tier}' AS {column_type}) AS tier\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        TextWideningE2ETestCase(
            description="a shorter text delta appends",
            first_type="VARCHAR(30)",
            second_type="VARCHAR(29)",
            second_tier="Platinum",
            second_declaration="",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Gold",), ("Platinum",)),
        ),
        TextWideningE2ETestCase(
            description="a longer text delta whose values fit appends",
            first_type="VARCHAR(30)",
            second_type="VARCHAR(31)",
            second_tier="Platinum",
            second_declaration="",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Gold",), ("Platinum",)),
        ),
        TextWideningE2ETestCase(
            description="a longer text delta with an overlong value fails and stores nothing",
            first_type="VARCHAR(30)",
            second_type="VARCHAR(31)",
            second_tier="Platinum member since the start",
            second_declaration="",
            expected_return_code=1,
            expected_fragment="varchar(30) would cut or change, such as 'Platinum member since",
            expected_rows=(("Gold",),),
        ),
        TextWideningE2ETestCase(
            description="a bare text declaration over a shorter column fails on an overlong value",
            first_type="VARCHAR(5)",
            second_type="VARCHAR(8)",
            second_tier="Platinum",
            second_declaration=",\n  columns (tier (type VARCHAR))",
            expected_return_code=1,
            expected_fragment="varchar(5) would cut or change, such as 'Platinum'",
            expected_rows=(("Gold",),),
        ),
        TextWideningE2ETestCase(
            description="an explicit length under on_schema_change fail casts longer text that fits",
            first_type="VARCHAR(30)",
            second_type="VARCHAR(31)",
            second_tier="Platinum",
            second_declaration=",\n  on_schema_change fail,\n  columns (tier (type VARCHAR(30)))",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Gold",), ("Platinum",)),
        ),
        TextWideningE2ETestCase(
            description="an explicit length under an enforced contract casts longer text that fits",
            first_type="VARCHAR(30)",
            second_type="VARCHAR(31)",
            second_tier="Platinum",
            second_declaration=",\n  contract enforced,\n  columns (tier (type VARCHAR(30)))",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Gold",), ("Platinum",)),
        ),
        TextWideningE2ETestCase(
            description="a longer text delta fails on trailing spaces the column cannot hold",
            first_type="VARCHAR(5)",
            second_type="VARCHAR(8)",
            second_tier="Gold   ",
            second_declaration="",
            expected_return_code=1,
            expected_fragment="varchar(5) would cut or change, such as 'Gold   '",
            expected_rows=(("Gold",),),
        ),
        TextWideningE2ETestCase(
            description="a longer text delta appends trailing spaces a CHAR column pads anyway",
            first_type="CHAR(5)",
            second_type="VARCHAR(8)",
            second_tier="Gold   ",
            second_declaration="",
            expected_return_code=0,
            expected_fragment="",
            expected_rows=(("Gold ",), ("Gold ",)),
        ),
        TextWideningE2ETestCase(
            description="an explicit shorter length fails on an overlong value",
            first_type="VARCHAR(5)",
            second_type="VARCHAR(8)",
            second_tier="Platinum",
            second_declaration=",\n  columns (tier (type VARCHAR(5)))",
            expected_return_code=1,
            expected_fragment="VARCHAR(5) would cut or change, such as 'Platinum'",
            expected_rows=(("Gold",),),
        ),
        TextWideningE2ETestCase(
            description="an ignored national change fails on text it would change",
            first_type="VARCHAR(30)",
            second_type="NVARCHAR(29)",
            second_tier="Płatinum Ωmega",
            second_declaration=",\n  on_schema_change ignore",
            expected_return_code=1,
            expected_fragment="varchar(30) would cut or change, such as 'Płatinum Ωmega'",
            expected_rows=(("Gold",),),
        ),
        TextWideningE2ETestCase(
            description="an ignored change to a number fails on one the column would print as a star",
            first_type="VARCHAR(5)",
            second_type="INT",
            second_tier="123456",
            second_declaration=",\n  on_schema_change ignore",
            expected_return_code=1,
            expected_fragment="varchar(5) would cut or change, such as '123456'",
            expected_rows=(("Gold",),),
        ),
        TextWideningE2ETestCase(
            description="an ignored national change appends text it keeps",
            first_type="VARCHAR(30)",
            second_type="NVARCHAR(29)",
            second_tier="Platinum",
            second_declaration=",\n  on_schema_change ignore",
            expected_return_code=0,
            expected_fragment="schema change ignored: type changes detected: tier",
            expected_rows=(("Gold",), ("Platinum",)),
        ),
        TextWideningE2ETestCase(
            description="a national text delta with non-Latin text is refused",
            first_type="VARCHAR(30)",
            second_type="NVARCHAR(29)",
            second_tier="Płatinum Ωmega",
            second_declaration="",
            expected_return_code=1,
            expected_fragment="append_new_columns does not support type changes: tier",
            expected_rows=(("Gold",),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_incremental_text_when_the_delta_type_changes_on_sqlserver_then_no_text_is_lost(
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
            "sql/models/tiers.sql": _MODEL.format(
                declaration="", tier="Gold", column_type=test_case.first_type
            ),
        },
    )
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        _ = (project_dir / "sql" / "models" / "tiers.sql").write_text(
            _MODEL.format(
                declaration=test_case.second_declaration,
                tier=test_case.second_tier,
                column_type=test_case.second_type,
            ),
            encoding="utf-8",
        )

        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        output: str = second.stdout + second.stderr
        assert second.returncode == test_case.expected_return_code, output
        assert test_case.expected_fragment in output, output
        assert _TYPE_KEPT not in output, output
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
