"""`sqb metrics query` answers metric queries on the project's built DuckDB relations."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.metrics._test_types import (
    MetricsParquetTestCase,
    MetricsQueryRefusalTestCase,
    MetricsQueryTestCase,
    MetricsTargetTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.metrics.helpers import (
    DATABASE_FILE,
    VARS_DATABASE,
    built_project,
    database_digest,
    parquet_rows,
    run_metrics,
)

_COUNTRY_USERS: tuple[str, ...] = (
    "query",
    "--metrics",
    "user_count",
    "--group-by",
    "dim_users__country",
)


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsQueryTestCase(
            description="CSV rows sort by the group-by, not by the seed's order",
            command=(*_COUNTRY_USERS, "--format", "csv"),
            expected_stdout="dim_users__country,user_count\nDE,1\nGB,2\n",
        ),
        MetricsQueryTestCase(
            description="a filtered sum and distinct count keep decimal digits in JSON",
            command=(
                "query",
                "--metrics",
                "total_revenue,order_count",
                "--group-by",
                "dim_users__country",
                "--format",
                "json",
            ),
            expected_stdout=(
                '[\n  {"dim_users__country": "GB", "total_revenue": 49.75, "order_count": 2}\n]\n'
            ),
        ),
        MetricsQueryTestCase(
            description="the table format aligns its columns under a rule",
            command=_COUNTRY_USERS,
            expected_stdout=(
                "dim_users__country  user_count\n"
                "------------------  ----------\n"
                "DE                  1\n"
                "GB                  2\n"
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_built_project_when_querying_metrics_then_stdout_holds_only_the_rows(
    test_case: MetricsQueryTestCase, tmp_path: Path
) -> None:
    project_dir: Path = built_project(tmp_path)
    before: str = database_digest(project_dir)

    answered: subprocess.CompletedProcess[str] = run_metrics(project_dir, test_case.command)

    assert answered.returncode == 0, answered.stdout + answered.stderr
    assert answered.stdout == test_case.expected_stdout
    assert database_digest(project_dir) == before


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsParquetTestCase(
            description="parquet keeps the result's own types",
            command=(*_COUNTRY_USERS, "--format", "parquet", "--output", "users.parquet"),
            expected_rows=[("DE", 1), ("GB", 2)],
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_built_project_when_querying_to_parquet_then_the_file_holds_the_rows(
    test_case: MetricsParquetTestCase, tmp_path: Path
) -> None:
    project_dir: Path = built_project(tmp_path)

    answered: subprocess.CompletedProcess[str] = run_metrics(project_dir, test_case.command)

    assert answered.returncode == 0, answered.stdout + answered.stderr
    assert answered.stdout == ""
    assert parquet_rows(project_dir / "users.parquet") == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsQueryRefusalTestCase(
            description="parquet needs a file to write",
            command=(*_COUNTRY_USERS, "--format", "parquet"),
            expected_returncode=64,
            expected_stderr_fragment="--format parquet writes a file",
        ),
        MetricsQueryRefusalTestCase(
            description="the output never overwrites the warehouse database",
            command=(*_COUNTRY_USERS, "--format", "csv", "--output", DATABASE_FILE),
            expected_returncode=64,
            expected_stderr_fragment="which query only reads",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_built_project_when_the_output_is_refused_then_the_database_is_unchanged(
    test_case: MetricsQueryRefusalTestCase, tmp_path: Path
) -> None:
    project_dir: Path = built_project(tmp_path)
    before: str = database_digest(project_dir)

    refused: subprocess.CompletedProcess[str] = run_metrics(project_dir, test_case.command)

    assert refused.returncode == test_case.expected_returncode, refused.stdout + refused.stderr
    assert test_case.expected_stderr_fragment in refused.stderr
    assert database_digest(project_dir) == before


@pytest.mark.parametrize(
    "test_case",
    (
        MetricsTargetTestCase(
            description="--target reads the relations that target built",
            build=("build", "--target", "qa"),
            connection=("", ""),
            command=(*_COUNTRY_USERS, "--format", "csv", "--target", "qa"),
            expected_returncode=0,
            expected_stdout="dim_users__country,user_count\nDE,1\nGB,2\n",
            expected_stderr_fragment="",
        ),
        MetricsTargetTestCase(
            description="the default target, unbuilt, cannot answer",
            build=("build", "--target", "qa"),
            connection=("", ""),
            command=(*_COUNTRY_USERS, "--format", "csv"),
            expected_returncode=5,
            expected_stdout="",
            expected_stderr_fragment="dim_users",
        ),
        MetricsTargetTestCase(
            description="--vars names the database the query connects to",
            build=("build", "--vars", '{"db": "other"}'),
            connection=VARS_DATABASE,
            command=(*_COUNTRY_USERS, "--format", "csv", "--vars", '{"db": "other"}'),
            expected_returncode=0,
            expected_stdout="dim_users__country,user_count\nDE,1\nGB,2\n",
            expected_stderr_fragment="",
        ),
        MetricsTargetTestCase(
            description="without the --vars it was built with, the query finds no database",
            build=("build", "--vars", '{"db": "other"}'),
            connection=VARS_DATABASE,
            command=(*_COUNTRY_USERS, "--format", "csv"),
            expected_returncode=5,
            expected_stdout="",
            expected_stderr_fragment="semantic_layer.db",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_one_built_target_when_querying_a_target_then_rows_come_from_that_target(
    test_case: MetricsTargetTestCase, tmp_path: Path
) -> None:
    project_dir: Path = built_project(tmp_path, test_case.build, test_case.connection)

    answered: subprocess.CompletedProcess[str] = run_metrics(project_dir, test_case.command)

    assert answered.returncode == test_case.expected_returncode, answered.stdout + answered.stderr
    assert answered.stdout == test_case.expected_stdout
    assert test_case.expected_stderr_fragment in answered.stderr
