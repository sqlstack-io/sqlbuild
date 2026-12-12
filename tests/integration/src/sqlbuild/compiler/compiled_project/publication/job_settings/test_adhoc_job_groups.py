"""A person's ad-hoc build naming only jobs runs each job as its own run, as `sqb server` launches it."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    duckdb_rows,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.job_settings._test_types import (
    AdhocJobGroupTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.job_settings.helpers import (
    GROUP_PROJECT_FILES,
    JobSettingsLocation,
    adhoc_run,
    job_settings_location,
    run_and_members,
)


@pytest.mark.parametrize(
    "test_case",
    [
        AdhocJobGroupTestCase(
            description="three jobs run as one group, each job after the one building what it reads",
            command=("build", "--select", "job:reports_job", "job:orders_job", "job:seeds_job"),
            expected_kind="job_group",
            expected_job_key=None,
            expected_narrowing=None,
            expected_members=[
                ("seeds_job", "success"),
                ("orders_job", "success"),
                ("reports_job", "success"),
            ],
            expected_status="success",
        ),
        AdhocJobGroupTestCase(
            description="one job runs as that job's run",
            command=("build", "--select", "job:orders_job"),
            expected_kind="job",
            expected_job_key="orders_job",
            expected_narrowing=None,
            expected_members=[],
            expected_status="success",
        ),
        AdhocJobGroupTestCase(
            description="one job narrowed after its name runs as that job's partial run",
            command=("build", "--select", "job:orders_job,orders"),
            expected_kind="job",
            expected_job_key="orders_job",
            expected_narrowing={"select": ["orders"], "exclude": []},
            expected_members=[],
            expected_status="success",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_build_naming_only_jobs_when_launched_ad_hoc_then_each_job_runs_as_its_own_run(
    test_case: AdhocJobGroupTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch, GROUP_PROJECT_FILES) as location:
        finished: dict[str, Any] = adhoc_run(location, list(test_case.command))
        run, members = run_and_members(location, finished["run_id"])
    assert (run["kind"], run["job_key"], run["narrowing"], run["status"]) == (
        test_case.expected_kind,
        test_case.expected_job_key,
        test_case.expected_narrowing,
        test_case.expected_status,
    ), run
    assert [(member["job_key"], member["status"]) for member in members] == (
        test_case.expected_members
    ), members
    assert duckdb_rows(location.project / "warehouse.duckdb", "SELECT COUNT(*) FROM orders") == [
        (2,)
    ]
