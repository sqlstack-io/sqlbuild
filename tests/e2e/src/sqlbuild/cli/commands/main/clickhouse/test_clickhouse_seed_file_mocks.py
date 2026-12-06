"""A ClickHouse unit test reads an unmocked seed's file typed as `sqb seed` loads it: Nullable."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseSeedFileMockE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    build_clickhouse_project_toml,
    build_unique_schema_name,
    cleanup_clickhouse_schema,
    create_clickhouse_schema,
)
from tests.e2e.src.sqlbuild.cli.commands.main.test.helpers import (
    SEED_FILE_CURRENCIES_CSV,
    seed_file_mock_files,
    seed_file_mock_test_sql,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

# Every seed column loads as Nullable, so EUR's empty note and JPY's empty flag are NULL.
_FILE_ROWS: str = (
    "SELECT 1 AS order_id, CAST(1.2700 AS Nullable(DECIMAL(10,4))) AS rate,\n"
    "    CAST('2026-02-01' AS Nullable(DATE)) AS valid_from, CAST(false AS Nullable(BOOLEAN)) AS active,\n"
    "    CAST('NA' AS Nullable(VARCHAR)) AS note\n"
    "  UNION ALL SELECT 2 AS order_id, CAST(1.0850 AS Nullable(DECIMAL(10,4))) AS rate,\n"
    "    CAST('2026-01-01' AS Nullable(DATE)) AS valid_from, CAST(true AS Nullable(BOOLEAN)) AS active,\n"
    "    CAST(NULL AS Nullable(VARCHAR)) AS note\n"
    "  UNION ALL SELECT 3 AS order_id, CAST(0.0067 AS Nullable(DECIMAL(10,4))) AS rate,\n"
    "    CAST('2026-03-01' AS Nullable(DATE)) AS valid_from, CAST(NULL AS Nullable(BOOLEAN)) AS active,\n"
    "    CAST('it''s a \\\\ rate' AS Nullable(VARCHAR)) AS note"
)
_NO_ROWS: str = (
    "SELECT CAST(NULL AS Nullable(UInt8)) AS order_id, CAST(NULL AS Nullable(DECIMAL(10,4))) AS rate,"
    " CAST(NULL AS Nullable(DATE)) AS valid_from, CAST(NULL AS Nullable(BOOLEAN)) AS active,"
    " CAST(NULL AS Nullable(VARCHAR)) AS note FROM (SELECT 1 AS one) AS none WHERE 1 = 0"
)


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseSeedFileMockE2ETestCase(
            description="empty cells read as NULL from the file",
            currencies_csv=SEED_FILE_CURRENCIES_CSV,
            expected_rows=_FILE_ROWS,
            expected_exit_code=0,
            expected_text="PASS=1  FAIL=0",
        ),
        ClickHouseSeedFileMockE2ETestCase(
            description="a file with only its header is a seed with no rows",
            currencies_csv="code,rate,valid_from,active,note\n",
            expected_rows=_NO_ROWS,
            expected_exit_code=0,
            expected_text="PASS=1  FAIL=0",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_unmocked_seed_when_testing_on_clickhouse_then_the_file_is_the_nullable_mock(
    test_case: ClickHouseSeedFileMockE2ETestCase,
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqb_seed_file_mocks")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="seed_file_mocks",
        repo_files=seed_file_mock_files(
            project_toml=build_clickhouse_project_toml(
                project_name="seed_file_mocks",
                schema_name=schema_name,
                config=clickhouse_e2e_config,
            ),
            currencies_csv=test_case.currencies_csv,
            test_sql=seed_file_mock_test_sql(expected_rows=test_case.expected_rows),
        ),
    )
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)
    try:
        tested: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "test", "--sql"), project_dir=project_dir
        )
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)

    output: str = tested.stdout + tested.stderr
    assert tested.returncode == test_case.expected_exit_code, output
    assert test_case.expected_text in output, output
