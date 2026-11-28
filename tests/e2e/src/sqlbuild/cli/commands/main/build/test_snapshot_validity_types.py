"""DuckDB E2E coverage: snapshot validity column types and where a returning hard-deleted key opens."""

import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    ReturningSnapshotKeyTestCase,
    SnapshotValidityTypeTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    SNAPSHOT_VALIDITY_DATABASE,
    load_raw_customers,
    snapshot_validity_project,
    warehouse_now,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    assert_snapshot_scd2_invariants,
    query_duckdb,
    run_sqb,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnapshotValidityTypeTestCase(
            description="a timestamp snapshot over TIMESTAMP keeps TIMESTAMP",
            strategy_config="snapshot_strategy timestamp,\n  updated_at updated_at,",
            updated_at_type="TIMESTAMP",
            expected_validity_types=("TIMESTAMP", "TIMESTAMP"),
        ),
        SnapshotValidityTypeTestCase(
            description="a timestamp snapshot over TIMESTAMPTZ takes TIMESTAMPTZ",
            strategy_config="snapshot_strategy timestamp,\n  updated_at updated_at,",
            updated_at_type="TIMESTAMPTZ",
            expected_validity_types=("TIMESTAMP WITH TIME ZONE", "TIMESTAMP WITH TIME ZONE"),
        ),
        SnapshotValidityTypeTestCase(
            description="a timestamp snapshot over DATE takes DATE",
            strategy_config="snapshot_strategy timestamp,\n  updated_at updated_at,",
            updated_at_type="DATE",
            expected_validity_types=("DATE", "DATE"),
        ),
        SnapshotValidityTypeTestCase(
            description="a check snapshot stamps both columns as plain TIMESTAMP",
            strategy_config="snapshot_strategy check,\n  check_columns [plan],",
            updated_at_type="TIMESTAMPTZ",
            expected_validity_types=("TIMESTAMP", "TIMESTAMP"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_snapshot_when_building_then_validity_columns_take_the_strategy_type(
    test_case: SnapshotValidityTypeTestCase, tmp_path: Path
) -> None:
    project_dir: Path = snapshot_validity_project(tmp_path, test_case.strategy_config)
    db_path: Path = project_dir / SNAPSHOT_VALIDITY_DATABASE
    load_raw_customers(
        db_path,
        test_case.updated_at_type,
        "(1, 'basic', '2026-01-01 10:00:00'), (2, 'basic', '2026-01-01 10:00:00')",
    )
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    load_raw_customers(db_path, test_case.updated_at_type, "(1, 'pro', '2026-01-02 10:00:00')")
    second: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert second.returncode == 0, second.stdout + second.stderr

    types: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT data_type FROM information_schema.columns WHERE table_schema = 'main' "
            "AND table_name = 'customer_plans' AND column_name IN ('valid_from', 'valid_to') "
            "ORDER BY column_name"
        ),
    )
    versions: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT customer_id, plan, valid_to IS NULL FROM main.customer_plans "
            "ORDER BY customer_id, valid_from"
        ),
    )
    assert tuple(row[0] for row in types) == test_case.expected_validity_types
    assert versions == [(1, "basic", False), (1, "pro", True), (2, "basic", False)]


@pytest.mark.parametrize(
    "test_case",
    [
        ReturningSnapshotKeyTestCase(
            description=(
                "a key returning before its close opens at the run that sees it return, "
                "one returning later opens at updated_at"
            ),
            rounds=(
                "(1, 'basic', '2026-01-01 10:00:00'), (2, 'basic', '2026-01-01 10:00:00'), "
                "(3, 'basic', '2026-01-01 10:00:00')",
                "(1, 'basic', '2026-01-01 10:00:00')",
                "(1, 'basic', '2026-01-01 10:00:00'), (2, 'pro', '2026-01-03 11:00:00'), "
                "(3, 'pro', '2099-01-05 09:00:00')",
            ),
            expected_stale_valid_from="2026-01-03 11:00",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_hard_deleted_keys_when_they_return_then_each_opens_after_its_close(
    test_case: ReturningSnapshotKeyTestCase, tmp_path: Path
) -> None:
    project_dir: Path = snapshot_validity_project(
        tmp_path, "snapshot_strategy timestamp,\n  updated_at updated_at,"
    )
    db_path: Path = project_dir / SNAPSHOT_VALIDITY_DATABASE
    run_stamps: list[Any] = []
    for rows in test_case.rounds:
        load_raw_customers(db_path, "TIMESTAMP", rows)
        run_stamps.append(warehouse_now(db_path))
        built: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert built.returncode == 0, built.stdout + built.stderr
    run_stamps.append(warehouse_now(db_path))

    versions: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT customer_id, plan, strftime(valid_from, '%Y-%m-%d %H:%M'), "
            "valid_from > LAG(valid_to) OVER (PARTITION BY customer_id ORDER BY valid_from), "
            "valid_to IS NULL FROM main.customer_plans ORDER BY customer_id, valid_from"
        ),
    )
    reopened_at: Any = query_duckdb(
        db_path=db_path,
        sql="SELECT valid_from FROM main.customer_plans WHERE customer_id = 2 AND valid_to IS NULL",
    )[0][0]
    assert run_stamps[-2] <= reopened_at <= run_stamps[-1], test_case.description
    returned_early_from: str = versions[2][2]
    assert versions == [
        (1, "basic", "2026-01-01 10:00", None, True),
        (2, "basic", "2026-01-01 10:00", None, False),
        (2, "pro", returned_early_from, True, True),
        (3, "basic", "2026-01-01 10:00", None, False),
        (3, "pro", "2099-01-05 09:00", True, True),
    ]
    assert returned_early_from != test_case.expected_stale_valid_from, test_case.description
    assert_snapshot_scd2_invariants(
        db_path=db_path, table_name="customer_plans", key_columns=("customer_id",)
    )
