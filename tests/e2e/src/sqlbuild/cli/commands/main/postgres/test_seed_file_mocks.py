"""A PostgreSQL unit test that doesn't mock a seed reads the seed's file, never the loaded table."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresSeedFileMockE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_postgres_project_toml,
    build_unique_schema_name,
    cleanup_postgres_schema,
)
from tests.e2e.src.sqlbuild.cli.commands.main.test.helpers import (
    SEED_FILE_CURRENCIES_CSV,
    seed_file_mock_files,
    seed_file_mock_test_sql,
    seed_file_rows_expected,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

# PostgreSQL reads a backslash in a standard string literal as itself.
_JPY_NOTE: str = "'it''s a \\ rate'"


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresSeedFileMockE2ETestCase(
            description="the test expects the file's rate, not the loaded table's",
            file_rate="1.5000",
            expected_rate="1.5000",
            expected_exit_code=0,
            expected_text="PASS=1  FAIL=0",
        ),
        PostgresSeedFileMockE2ETestCase(
            description="expecting the loaded table's rate fails against the file",
            file_rate="1.5000",
            expected_rate="1.2700",
            expected_exit_code=1,
            expected_text="FAIL=1",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_loaded_seed_whose_file_changed_when_testing_then_the_test_reads_the_file(
    test_case: PostgresSeedFileMockE2ETestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqb_seed_file_mocks")
    expected_rows: str = seed_file_rows_expected(jpy_note=_JPY_NOTE).replace(
        "CAST(1.2700 AS", f"CAST({test_case.expected_rate} AS", 1
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="seed_file_mocks",
        repo_files=seed_file_mock_files(
            project_toml=build_postgres_project_toml(
                project_name="seed_file_mocks", schema_name=schema_name, config=postgres_e2e_config
            ),
            currencies_csv=SEED_FILE_CURRENCIES_CSV,
            test_sql=seed_file_mock_test_sql(expected_rows=expected_rows),
        ),
    )
    try:
        seeded: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "seed"), project_dir=project_dir
        )
        _ = (project_dir / "sql/seeds/currencies.csv").write_text(
            SEED_FILE_CURRENCIES_CSV.replace("GBP,1.2700", f"GBP,{test_case.file_rate}"),
            encoding="utf-8",
        )

        tested: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "test", "--sql"), project_dir=project_dir
        )
    finally:
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)

    assert seeded.returncode == 0, seeded.stdout + seeded.stderr
    output: str = tested.stdout + tested.stderr
    assert tested.returncode == test_case.expected_exit_code, output
    assert test_case.expected_text in output, output
