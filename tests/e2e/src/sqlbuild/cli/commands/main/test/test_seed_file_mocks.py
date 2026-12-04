"""`sqb test`: a unit test that doesn't mock a seed reads the seed's CSV file as its mock."""

from pathlib import Path
from subprocess import CompletedProcess

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.test._test_types import SeedFileMockE2ETestCase
from tests.e2e.src.sqlbuild.cli.commands.main.test.helpers import (
    SEED_FILE_CURRENCIES_CSV,
    SNOWFLAKE_FILES,
    seed_file_mock_files,
    seed_file_mock_test_sql,
    seed_file_rows_expected,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_DUCKDB_PROJECT_TOML: str = (
    'name = "seed_file_mocks"\nadapter = "duckdb"\n\n'
    '[connection]\ndatabase = "seed_file_mocks.duckdb"\n'
)
_COMMANDS: dict[str, tuple[str, ...]] = {
    "snowflake": ("--no-color", "test", "--sql", "--run-on", "local"),
    "duckdb": ("--no-color", "test", "--sql"),
}
_PROJECT_TOML: dict[str, str] = {
    "snowflake": SNOWFLAKE_FILES["sqlbuild_project.toml"],
    "duckdb": _DUCKDB_PROJECT_TOML,
}
# Snowflake reads `\\` in a string literal as one backslash; DuckDB reads `\` as itself.
_SNOWFLAKE_JPY_NOTE: str = "'it''s a \\\\ rate'"
_DUCKDB_JPY_NOTE: str = "'it''s a \\ rate'"


@pytest.mark.parametrize(
    "test_case",
    (
        SeedFileMockE2ETestCase(
            description="snowflake run locally reads typed rows, nulls and quotes from the file",
            adapter="snowflake",
            currencies_csv=SEED_FILE_CURRENCIES_CSV,
            test_sql=seed_file_mock_test_sql(
                expected_rows=seed_file_rows_expected(jpy_note=_SNOWFLAKE_JPY_NOTE)
            ),
            expected_exit_code=0,
            expected_text="PASS=1  FAIL=0",
        ),
        SeedFileMockE2ETestCase(
            description="duckdb runs on its warehouse without the seed ever being loaded",
            adapter="duckdb",
            currencies_csv=SEED_FILE_CURRENCIES_CSV,
            test_sql=seed_file_mock_test_sql(
                expected_rows=seed_file_rows_expected(jpy_note=_DUCKDB_JPY_NOTE)
            ),
            expected_exit_code=0,
            expected_text="PASS=1  FAIL=0",
        ),
        SeedFileMockE2ETestCase(
            description="a changed value in the file fails the test",
            adapter="snowflake",
            currencies_csv=SEED_FILE_CURRENCIES_CSV.replace("GBP,1.2700", "GBP,1.5000"),
            test_sql=seed_file_mock_test_sql(
                expected_rows=seed_file_rows_expected(jpy_note=_SNOWFLAKE_JPY_NOTE)
            ),
            expected_exit_code=1,
            expected_text="expected 1.2700, actual 1.5000",
        ),
        SeedFileMockE2ETestCase(
            description="a __seed__ mock replaces the file",
            adapter="duckdb",
            currencies_csv=SEED_FILE_CURRENCIES_CSV,
            test_sql=seed_file_mock_test_sql(
                mock_ctes=(
                    "__seed__currencies AS (\n"
                    "  SELECT 'GBP' AS code, CAST(2.0 AS DECIMAL(10,4)) AS rate,"
                    " CAST('2030-01-01' AS DATE) AS valid_from, TRUE AS active,"
                    " CAST('mocked' AS VARCHAR) AS note\n"
                    "),\n"
                ),
                expected_rows=(
                    "SELECT 1 AS order_id, CAST(2.0 AS DECIMAL(10,4)) AS rate,"
                    " CAST('2030-01-01' AS DATE) AS valid_from, TRUE AS active,"
                    " CAST('mocked' AS VARCHAR) AS note"
                ),
            ),
            expected_exit_code=0,
            expected_text="PASS=1  FAIL=0",
        ),
        SeedFileMockE2ETestCase(
            description="a file with only its header is a seed with no rows",
            adapter="snowflake",
            currencies_csv="code,rate,valid_from,active,note\n",
            test_sql=seed_file_mock_test_sql(
                expected_rows=(
                    "SELECT CAST(NULL AS INTEGER) AS order_id, CAST(NULL AS DECIMAL(10,4)) AS rate,"
                    " CAST(NULL AS DATE) AS valid_from, CAST(NULL AS BOOLEAN) AS active,"
                    " CAST(NULL AS VARCHAR) AS note WHERE 1 = 0"
                )
            ),
            expected_exit_code=0,
            expected_text="PASS=1  FAIL=0",
        ),
        SeedFileMockE2ETestCase(
            description="a file over 256 KiB fails the test and says to mock the seed",
            adapter="duckdb",
            currencies_csv=SEED_FILE_CURRENCIES_CSV
            + "".join(f"X{row:06d},1.0000,2026-01-01,true,padding\n" for row in range(9000)),
            test_sql=seed_file_mock_test_sql(
                expected_rows=seed_file_rows_expected(jpy_note=_DUCKDB_JPY_NOTE)
            ),
            expected_exit_code=1,
            expected_text=(
                "more than the 262144 a test reads from a file;"
                " mock it with a `__seed__currencies` CTE"
            ),
        ),
        SeedFileMockE2ETestCase(
            description="a file over 1,000 rows fails the test and says to mock the seed",
            adapter="duckdb",
            currencies_csv=SEED_FILE_CURRENCIES_CSV
            + "".join(f"X{row:04d},1,2026-01-01,true,\n" for row in range(998)),
            test_sql=seed_file_mock_test_sql(
                expected_rows=seed_file_rows_expected(jpy_note=_DUCKDB_JPY_NOTE)
            ),
            expected_exit_code=1,
            expected_text="holds 1001 rows, more than the 1000 a test reads from a file",
        ),
        SeedFileMockE2ETestCase(
            description="--run-on local refuses a seed column DuckDB can't hold, naming the seed",
            adapter="snowflake",
            currencies_csv=SEED_FILE_CURRENCIES_CSV,
            note_type="GEOGRAPHY",
            test_sql=seed_file_mock_test_sql(
                expected_rows=seed_file_rows_expected(jpy_note=_SNOWFLAKE_JPY_NOTE)
            ),
            expected_exit_code=2,
            expected_text="seed type: GEOGRAPHY (currencies.NOTE)",
            absent_texts=("SBL0002",),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_unit_test_reading_an_unmocked_seed_when_testing_then_the_seed_file_is_its_mock(
    tmp_path: Path, test_case: SeedFileMockE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="seed_file_mocks",
        repo_files=seed_file_mock_files(
            project_toml=_PROJECT_TOML[test_case.adapter],
            currencies_csv=test_case.currencies_csv,
            test_sql=test_case.test_sql,
            note_type=test_case.note_type,
        ),
    )

    result: CompletedProcess[str] = run_sqb(
        command=_COMMANDS[test_case.adapter], project_dir=project
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert test_case.expected_text in output, output
    assert not any(text in output for text in test_case.absent_texts), output
