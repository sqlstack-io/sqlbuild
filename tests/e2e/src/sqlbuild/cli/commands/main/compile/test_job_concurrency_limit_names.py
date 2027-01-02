"""Installed-CLI coverage of renamed job keys: concurrency limits, container limits, `server.toml` and `location-worker`."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    JobConcurrencyLimitNameTestCase,
    JobContainerLimitsTestCase,
    LocationWorkerServeTestCase,
    PoolCapsServerTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

PROJECT_TOML: str = (
    'name = "limits"\nadapter = "duckdb"\n\n'
    '[connection]\ndatabase = "limits.duckdb"\n\n[rules]\nselect = []\n\n'
)
ORDERS_MODEL: str = "MODEL (description 'Orders.', materialized table);\nSELECT 1 AS order_id\n"
ORDERS_JOB: str = 'name = "orders_job"\ndescription = "Build orders."\nselect = "orders"\n'


@pytest.mark.parametrize(
    "test_case",
    [
        JobConcurrencyLimitNameTestCase(
            description="a job takes a limit the project declares",
            project_limits="[job_concurrency_limits]\norders_api = 1\n",
            job_limits="job_concurrency_limits = { orders_api = 1 }\n",
            expected_exit_code=0,
            expected_fragments=("Project compiled",),
        ),
        JobConcurrencyLimitNameTestCase(
            description="[pools] in the project is an unknown key",
            project_limits="[pools]\norders_api = 1\n",
            job_limits="",
            expected_exit_code=1,
            expected_fragments=(
                "error[D001]",
                "the top level contains unknown key(s): pools",
                "job_concurrency_limits",
            ),
        ),
        JobConcurrencyLimitNameTestCase(
            description="pools on a job is an unknown job key",
            project_limits="[job_concurrency_limits]\norders_api = 1\n",
            job_limits="pools = { orders_api = 1 }\n",
            expected_exit_code=1,
            expected_fragments=(
                "error[D017]",
                "orchestration/jobs/orders_job.toml:4:1: unknown job key 'pools'",
                "job_concurrency_limits",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_limit_names_when_compiling_then_only_job_concurrency_limits_are_accepted(
    test_case: JobConcurrencyLimitNameTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="limits",
        repo_files={
            "sqlbuild_project.toml": PROJECT_TOML + test_case.project_limits,
            "sql/models/orders.sql": ORDERS_MODEL,
            "orchestration/jobs/orders_job.toml": ORDERS_JOB + test_case.job_limits,
        },
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("compile",), project_dir=project_dir
    )
    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert {
        fragment: fragment in output for fragment in test_case.expected_fragments
    } == dict.fromkeys(test_case.expected_fragments, True), output


@pytest.mark.parametrize(
    "test_case",
    [
        JobContainerLimitsTestCase(
            description="[container_limits] bounds the job's container",
            job_table='\n[container_limits]\nmemory = "2g"\ncpus = 0.5\npids = 256\n',
            expected_exit_code=0,
            expected_fragments=("Project compiled",),
        ),
        JobContainerLimitsTestCase(
            description="[resources] is an unknown job key",
            job_table='\n[resources]\nmemory = "2g"\n',
            expected_exit_code=1,
            expected_fragments=(
                "error[D017]",
                "orchestration/jobs/orders_job.toml:5:2: unknown job key 'resources'",
                "container_limits",
            ),
        ),
        JobContainerLimitsTestCase(
            description="an invalid limit names the container_limits table",
            job_table="\n[container_limits]\ncpus = 0\n",
            expected_exit_code=1,
            expected_fragments=("container_limits", "cpus"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_jobs_container_limits_when_compiling_then_only_container_limits_is_accepted(
    test_case: JobContainerLimitsTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="limits",
        repo_files={
            "sqlbuild_project.toml": PROJECT_TOML,
            "sql/models/orders.sql": ORDERS_MODEL,
            "orchestration/jobs/orders_job.toml": ORDERS_JOB + test_case.job_table,
        },
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("compile",), project_dir=project_dir
    )
    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert {
        fragment: fragment in output for fragment in test_case.expected_fragments
    } == dict.fromkeys(test_case.expected_fragments, True), output


@pytest.mark.parametrize(
    "test_case",
    [
        LocationWorkerServeTestCase(
            description="location serve is refused and location-worker serve is listed",
            expected_refused=(2, "invalid choice: 'serve'"),
            expected_usage=(0, "usage: sqb location-worker", "{serve}"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_location_serve_when_run_then_the_parser_refuses_it_and_location_worker_serve_takes_its_place(
    test_case: LocationWorkerServeTestCase, tmp_path: Path
) -> None:
    arguments: tuple[str, ...] = (
        "--server",
        "http://127.0.0.1:9",
        "--location-id",
        "0191f0aa-0000-7000-8000-000000000001",
        "--target",
        "dev",
    )
    refused: subprocess.CompletedProcess[str] = run_sqb(
        command=("location", "serve", *arguments), project_dir=tmp_path
    )
    described: subprocess.CompletedProcess[str] = run_sqb(
        command=("location-worker", "--help"), project_dir=tmp_path
    )
    refusal_code, refusal = test_case.expected_refused
    usage_code, usage, choices = test_case.expected_usage
    assert (
        refused.returncode,
        refusal in refused.stderr,
        described.returncode,
        usage in described.stdout and choices in described.stdout,
    ) == (refusal_code, True, usage_code, True), (
        refused.stderr + described.stdout + described.stderr
    )


@pytest.mark.parametrize(
    "test_case",
    [
        PoolCapsServerTestCase(
            description="pool_caps on a sandbox worker is an unknown field",
            expected_exit_code=1,
            expected_fragments=("unknown field `pool_caps`", "job_concurrency_caps"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_pool_caps_in_server_toml_when_the_server_starts_then_it_names_the_unknown_field(
    test_case: PoolCapsServerTestCase, tmp_path: Path
) -> None:
    config: Path = tmp_path / "server.toml"
    config.write_text(
        '[server]\nhost = "127.0.0.1"\nport = 9\n\n'
        '[[sandbox_workers.local]]\nlocation = "shop"\ntarget = "dev"\nserver_url = "http://127.0.0.1:9"\n'
        f'slots = 1\nproject_dir = "{tmp_path}"\nexecutable = "/usr/bin/false"\n\n'
        "[sandbox_workers.local.pool_caps]\norders_api = 1\n",
        encoding="utf-8",
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("server", "--config", str(config)),
        project_dir=tmp_path,
        env={"SQLBUILD_CONTROL_DATABASE_URL": f"sqlite://{tmp_path / 'control.sqlite3'}"},
    )
    assert (
        result.returncode,
        {fragment: fragment in result.stderr for fragment in test_case.expected_fragments},
    ) == (
        test_case.expected_exit_code,
        dict.fromkeys(test_case.expected_fragments, True),
    ), result.stdout + result.stderr
