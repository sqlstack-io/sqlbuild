"""`sqb build --changed` on Postgres after a failed build and after a build that never recorded its end."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    CHANGED_BUILDS_FAILED_BUILD_FIXTURE,
    add_changed_overlay,
    changed_failed_build_outcome,
    changed_in_flight_outcome,
    run_changed_build,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    ChangedFailedBuildOutcome,
    ChangedInFlightOutcome,
    PostgresChangedFailedBuildE2ETestCase,
    PostgresChangedInFlightE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    prepare_postgres_changed_project,
)

ORDER_LOG_MODELS: frozenset[str] = frozenset({"order_log", "order_log_totals"})
EVERY_MODEL: frozenset[str] = ORDER_LOG_MODELS | {"stg_orders", "stg_customers", "customer_orders"}


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresChangedFailedBuildE2ETestCase(
            description="failed_append_log",
            expected_outcome=ChangedFailedBuildOutcome(
                failed=(1, frozenset()),
                repaired=(0, ORDER_LOG_MODELS),
                again=(0, frozenset()),
                appended_rows=(2, 2),
                phases={
                    "order_log": [
                        "started",
                        "started",
                        "started",
                        "succeeded",
                        "succeeded",
                        "superseded",
                    ],
                    "order_log_totals": [
                        "started",
                        "started",
                        "started",
                        "succeeded",
                        "succeeded",
                        "superseded",
                    ],
                },
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_failed_build_when_changed_builds_follow_within_the_skew_then_nothing_runs_twice(
    test_case: PostgresChangedFailedBuildE2ETestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    project_dir, warehouse = prepare_postgres_changed_project(
        tmp_path=tmp_path, config=postgres_e2e_config
    )
    add_changed_overlay(project_dir, CHANGED_BUILDS_FAILED_BUILD_FIXTURE)

    assert run_changed_build(project_dir, ()) == EVERY_MODEL
    assert changed_failed_build_outcome(project_dir, warehouse) == test_case.expected_outcome


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresChangedInFlightE2ETestCase(
            description="killed_append_log",
            expected_outcome=ChangedInFlightOutcome(
                killed=["started", "started", "succeeded"],
                ran=ORDER_LOG_MODELS,
                phases=["started", "started", "started", "succeeded", "succeeded"],
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_that_never_recorded_its_end_when_building_with_changed_then_its_execution_stays_unfinished(
    test_case: PostgresChangedInFlightE2ETestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    project_dir, warehouse = prepare_postgres_changed_project(
        tmp_path=tmp_path, config=postgres_e2e_config
    )
    add_changed_overlay(project_dir, CHANGED_BUILDS_FAILED_BUILD_FIXTURE)

    assert run_changed_build(project_dir, ()) == EVERY_MODEL
    assert changed_in_flight_outcome(project_dir, warehouse) == test_case.expected_outcome
