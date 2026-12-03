from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.bigquery._test_types import (
    BigQueryDateSnapshotE2ETestCase,
    BigQueryDateSnapshotValidityE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.bigquery.helpers import (
    build_bigquery_date_snapshot_project_files,
    build_bigquery_project_toml,
    cleanup_bigquery_dataset,
    execute_bigquery_sql,
    fetch_bigquery_rows,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    run_sqb,
    stringify_warehouse_rows,
)
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import build_unique_dataset_name


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryDateSnapshotE2ETestCase(
            description="closes a date-typed version on bigquery",
            expected_rows=(
                ("1", "basic", "2026-01-01", "2026-01-01", "2026-01-02", "DATE"),
                ("1", "pro", "2026-01-02", "2026-01-02", None, "DATE"),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_date_updated_at_snapshot_when_a_version_closes_on_bigquery_then_dates_are_kept(
    tmp_path: Path,
    test_case: BigQueryDateSnapshotE2ETestCase,
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_snapshot_date")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_date_snapshot",
        repo_files=build_bigquery_date_snapshot_project_files(
            project_toml=build_bigquery_project_toml(
                project_name="bigquery_date_snapshot", dataset_name=dataset_name
            ),
            dataset_name=dataset_name,
        ),
    )
    raw_plans: str = relation_name(dataset_name=dataset_name, name="raw_plans")
    plan_days: str = relation_name(dataset_name=dataset_name, name="plan_days")

    try:
        execute_bigquery_sql(
            dataset_name=dataset_name,
            sql=(
                f"CREATE TABLE {raw_plans} AS SELECT 1 AS customer_id, 'basic' AS plan, "
                "TIMESTAMP '2026-01-01 10:00:00' AS updated_at"
            ),
        )
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        execute_bigquery_sql(
            dataset_name=dataset_name,
            sql=(
                f"UPDATE {raw_plans} SET plan = 'pro', "
                "updated_at = TIMESTAMP '2026-01-02 09:00:00' WHERE customer_id = 1"
            ),
        )
        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert (first.returncode, second.returncode) == (0, 0), (
            first.stdout + first.stderr + second.stdout + second.stderr
        )
        assert (
            stringify_warehouse_rows(
                fetch_bigquery_rows(
                    dataset_name=dataset_name,
                    sql=(
                        "SELECT customer_id, plan, updated_on, valid_from, valid_to, "
                        "(SELECT data_type FROM "
                        f"`{dataset_name}`.INFORMATION_SCHEMA.COLUMNS "
                        "WHERE table_name = 'plan_days' AND column_name = 'valid_to') "
                        f"FROM {plan_days} ORDER BY valid_from"
                    ),
                )
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryDateSnapshotE2ETestCase(
            description="stamps the run's day on a deleted and a returning key on bigquery",
            expected_rows=(
                ("1", "basic", "2026-01-01", None, "DATE"),
                ("2", "basic", "2026-01-01", "today", "DATE"),
                ("2", "basic", "today", None, "DATE"),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_date_updated_at_snapshot_when_a_key_is_deleted_and_returns_on_bigquery_then_dates_are_kept(
    tmp_path: Path,
    test_case: BigQueryDateSnapshotE2ETestCase,
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_snapshot_date")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_date_snapshot",
        repo_files=build_bigquery_date_snapshot_project_files(
            project_toml=build_bigquery_project_toml(
                project_name="bigquery_date_snapshot", dataset_name=dataset_name
            ),
            dataset_name=dataset_name,
            snapshot_config="  invalidate_hard_deletes true,\n",
        ),
    )
    raw_plans: str = relation_name(dataset_name=dataset_name, name="raw_plans")
    plan_days: str = relation_name(dataset_name=dataset_name, name="plan_days")

    try:
        execute_bigquery_sql(
            dataset_name=dataset_name,
            sql=(
                f"CREATE TABLE {raw_plans} AS "
                "SELECT customer_id, 'basic' AS plan, TIMESTAMP '2026-01-01 10:00:00' AS updated_at "
                "FROM UNNEST([1, 2]) AS customer_id"
            ),
        )
        builds: list[subprocess.CompletedProcess[str]] = [
            run_sqb(command=("--no-color", "build"), project_dir=project_dir)
        ]
        execute_bigquery_sql(
            dataset_name=dataset_name, sql=f"DELETE FROM {raw_plans} WHERE customer_id = 2"
        )
        builds.append(run_sqb(command=("--no-color", "build"), project_dir=project_dir))
        # The key returns with a version older than its close, so it reopens on the run's day.
        execute_bigquery_sql(
            dataset_name=dataset_name,
            sql=(f"INSERT INTO {raw_plans} VALUES (2, 'basic', TIMESTAMP '2026-01-01 10:00:00')"),
        )
        builds.append(run_sqb(command=("--no-color", "build"), project_dir=project_dir))

        assert tuple(build.returncode for build in builds) == (0, 0, 0), "".join(
            build.stdout + build.stderr for build in builds
        )
        assert (
            stringify_warehouse_rows(
                fetch_bigquery_rows(
                    dataset_name=dataset_name,
                    sql=(
                        "SELECT customer_id, plan, "
                        "IF(valid_from = CURRENT_DATE(), 'today', CAST(valid_from AS STRING)), "
                        "IF(valid_to = CURRENT_DATE(), 'today', CAST(valid_to AS STRING)), "
                        "(SELECT data_type FROM "
                        f"`{dataset_name}`.INFORMATION_SCHEMA.COLUMNS "
                        "WHERE table_name = 'plan_days' AND column_name = 'valid_to') "
                        f"FROM {plan_days} ORDER BY customer_id, valid_from"
                    ),
                )
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryDateSnapshotValidityE2ETestCase(
            description="an execution-time first version keeps the DATE type on bigquery",
            strategy_lines="  snapshot_strategy timestamp,\n",
            snapshot_config="  initial_valid_from execution_time,\n",
            expected_rows=(("1", "basic", "2026-01-01", "today", "2026-01-02", "DATE,DATE", "2"),),
        ),
        BigQueryDateSnapshotValidityE2ETestCase(
            description="a check snapshot from updated_at stamps timestamps on bigquery",
            strategy_lines="  snapshot_strategy check,\n  check_columns [plan],\n",
            snapshot_config="  initial_valid_from updated_at,\n",
            expected_rows=(
                (
                    "1",
                    "basic",
                    "2026-01-01",
                    "2026-01-01 00:00:00+00",
                    "today",
                    "TIMESTAMP,TIMESTAMP",
                    "2",
                ),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_date_updated_at_snapshot_with_other_validity_when_a_version_closes_on_bigquery_then_types_match(
    tmp_path: Path,
    test_case: BigQueryDateSnapshotValidityE2ETestCase,
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_snapshot_date")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_date_snapshot",
        repo_files=build_bigquery_date_snapshot_project_files(
            project_toml=build_bigquery_project_toml(
                project_name="bigquery_date_snapshot", dataset_name=dataset_name
            ),
            dataset_name=dataset_name,
            snapshot_config=test_case.snapshot_config,
            strategy_lines=test_case.strategy_lines,
        ),
    )
    raw_plans: str = relation_name(dataset_name=dataset_name, name="raw_plans")
    plan_days: str = relation_name(dataset_name=dataset_name, name="plan_days")

    try:
        execute_bigquery_sql(
            dataset_name=dataset_name,
            sql=(
                f"CREATE TABLE {raw_plans} AS SELECT 1 AS customer_id, 'basic' AS plan, "
                "TIMESTAMP '2026-01-01 10:00:00' AS updated_at"
            ),
        )
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        execute_bigquery_sql(
            dataset_name=dataset_name,
            sql=(
                f"UPDATE {raw_plans} SET plan = 'pro', "
                "updated_at = TIMESTAMP '2026-01-02 09:00:00' WHERE customer_id = 1"
            ),
        )
        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert (first.returncode, second.returncode) == (0, 0), (
            first.stdout + first.stderr + second.stdout + second.stderr
        )
        assert (
            stringify_warehouse_rows(
                fetch_bigquery_rows(
                    dataset_name=dataset_name,
                    sql=(
                        "SELECT customer_id, plan, updated_on, "
                        "IF(DATE(valid_from) = CURRENT_DATE(), 'today', "
                        "CAST(valid_from AS STRING)), "
                        "IF(DATE(valid_to) = CURRENT_DATE(), 'today', CAST(valid_to AS STRING)), "
                        "(SELECT STRING_AGG(data_type, ',' ORDER BY column_name) FROM "
                        f"`{dataset_name}`.INFORMATION_SCHEMA.COLUMNS "
                        "WHERE table_name = 'plan_days' "
                        "AND column_name IN ('valid_from', 'valid_to')), "
                        f"(SELECT COUNT(*) FROM {plan_days}) "
                        f"FROM {plan_days} WHERE valid_to IS NOT NULL"
                    ),
                )
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)
