"""Worker tests queue their runs; only named schedule tests schedule them, so a test's outcome
never depends on the time of day it runs at."""

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    CronScheduleTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    cron_scheduled,
)


@pytest.mark.parametrize(
    "test_case",
    [
        CronScheduleTestCase(
            "the schedule tests: a group's dependencies on its own tick, scheduler crash "
            "catch-up, and development's paused triggers (the compose test's deploy/project "
            "schedule is the shipped example, outside these tests)",
            expected_scheduled=frozenset(
                {
                    "helpers.py::scheduler_crash_history",
                    "test_dev.py::test_given_development_when_reloaded_and_restarted_then_local_scope_and_paused_defaults_survive",
                    "test_worker.py::test_given_a_scheduled_group_when_workers_execute_then_dependencies_and_failure_policy_hold",
                    "development_orders/jobs/annual_orders_job.toml",
                    "deadline_member/job_groups/deadline_orders_job_group.toml",
                    "held_member/job_groups/held_orders_job_group.toml",
                }
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_the_worker_tests_when_scanned_then_only_the_named_schedule_tests_schedule_by_cron(
    test_case: CronScheduleTestCase,
) -> None:
    assert cron_scheduled() == test_case.expected_scheduled
