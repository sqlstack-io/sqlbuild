"""A person's ad-hoc build naming only jobs runs each job as its own run, as `sqb server` launches it."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    duckdb_rows,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.job_settings._test_types import (
    AdhocGroupRerunTestCase,
    AdhocJobGroupTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.job_settings.helpers import (
    GROUP_PROJECT_FILES,
    JobSettingsLocation,
    adhoc_run,
    job_settings_location,
    rerun_nodes,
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


@pytest.mark.parametrize(
    "test_case",
    [
        AdhocGroupRerunTestCase(
            description="a rerun of one node of a group of named jobs runs only the member holding it",
            command=("build", "--select", "job:reports_job", "job:orders_job", "job:seeds_job"),
            nodes=["model:order_summary"],
            expected_status="success",
            expected_members=[("reports_job", "success")],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_of_named_jobs_when_a_person_reruns_some_of_its_nodes_then_only_the_members_holding_them_run(
    test_case: AdhocGroupRerunTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    location: JobSettingsLocation
    with job_settings_location(tmp_path, monkeypatch, GROUP_PROJECT_FILES) as location:
        source: dict[str, Any] = adhoc_run(location, list(test_case.command))
        finished: dict[str, Any] = rerun_nodes(location, source["run_id"], test_case.nodes)
        run, members = run_and_members(location, finished["run_id"])
    assert (run["status"], [(member["job_key"], member["status"]) for member in members]) == (
        test_case.expected_status,
        test_case.expected_members,
    ), (run, members)
