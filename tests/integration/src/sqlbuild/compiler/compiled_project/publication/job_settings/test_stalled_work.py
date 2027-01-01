"""A real location's progress keeps long plans and republishes waiting; its silence fails them at their limit."""

from __future__ import annotations

import os
import signal
import sys
import time
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    location_process,
    snapshot_api,
    wait_for_generation,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.job_settings._test_types import (
    StalledWorkTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.job_settings.helpers import (
    JobSettingsLocation,
    ask_work,
    job_settings_location,
    runtime_pids,
    signal_runtimes,
    wait_for_changed_build,
    wait_for_finish,
    wait_for_step,
    work_failure,
    work_pending,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_login,
    provision_person,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

_HELD: str = '''\
import time
from pathlib import Path

from sqlbuild.assets import AssetContext, asset
from sqlbuild.discovery import Discovered, Item, discover

HOLD = Path({hold!r})
RELEASE = Path({release!r})


@discover
def fulfilment_plan() -> Discovered:
    """One step; discovery waits while the hold file exists."""
    while HOLD.exists():
        time.sleep(0.2)
    return Discovered(items=[Item(id="pick")], tags={{"release": RELEASE.read_text()}})


@asset(for_each=fulfilment_plan)
def fulfil(ctx: AssetContext) -> None:
    """Run one step."""
'''


@pytest.mark.skipif(sys.platform != "linux", reason="Stops and continues processes by signal")
@pytest.mark.parametrize(
    "test_case",
    [
        StalledWorkTestCase(
            description="a plan",
            kind="plans",
            expected_step="Planning in the project interpreter",
            limit_seconds=30,
            expected_failure="stopped reporting progress on this plan for over 30 seconds",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_long_plan_when_its_location_reports_progress_or_falls_silent_then_it_waits_or_fails_at_its_limit(
    test_case: StalledWorkTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # One plan slot, whose runtime a first plan starts, so stopping every runtime stops the next plan.
    monkeypatch.setenv("SQLBUILD_CONTROL_PLAN_SLOTS", "1")
    with job_settings_location(tmp_path, monkeypatch) as location:
        wait_for_changed_build(tmp_path / "control/.sqlbuild/control.sqlite3")
        _ = wait_for_finish(location, test_case.kind, ask_work(location, test_case.kind), 120)
        interpreters: list[int] = runtime_pids(location.served.pid)
        signal_runtimes(interpreters, signal.SIGSTOP)
        try:
            request_id: str = ask_work(location, test_case.kind)
            wait_for_step(location, test_case.kind, test_case.expected_step, request_id)
            held: float = time.monotonic() + test_case.limit_seconds + 10
            while time.monotonic() < held:
                assert work_pending(location, test_case.kind, request_id)
                time.sleep(2)
        finally:
            signal_runtimes(interpreters, signal.SIGCONT)
        finished: dict[str, Any] = wait_for_finish(location, test_case.kind, request_id, 120)
        assert test_case.expected_failure not in str(finished), finished
        assert work_failure(test_case.kind, finished) is None, finished

        signal_runtimes(interpreters, signal.SIGSTOP)
        try:
            request_id = ask_work(location, test_case.kind)
            wait_for_step(location, test_case.kind, test_case.expected_step, request_id)
            os.kill(location.served.pid, signal.SIGSTOP)
            silent: float = time.monotonic()
            try:
                failed: dict[str, Any] = wait_for_finish(
                    location, test_case.kind, request_id, test_case.limit_seconds + 30
                )
                elapsed: float = time.monotonic() - silent
            finally:
                os.kill(location.served.pid, signal.SIGCONT)
        finally:
            signal_runtimes(interpreters, signal.SIGCONT)
        failure: str | None = work_failure(test_case.kind, failed)
        assert failure is not None and test_case.expected_failure in failure, failed
        assert test_case.limit_seconds - 5 <= elapsed <= test_case.limit_seconds + 15, elapsed


@pytest.mark.skipif(sys.platform != "linux", reason="Stops and continues processes by signal")
@pytest.mark.parametrize(
    "test_case",
    [
        StalledWorkTestCase(
            description="a republish",
            kind="republish",
            expected_step="Compiling and publishing",
            limit_seconds=60,
            expected_failure="stopped reporting progress on this republish for over 60 seconds",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_long_republish_when_its_location_reports_progress_or_falls_silent_then_it_waits_or_fails_at_its_limit(
    test_case: StalledWorkTestCase, tmp_path: Path
) -> None:
    hold: Path = tmp_path / "hold"
    release: Path = tmp_path / "release"
    release.write_text("0.1.0")
    project: Path = tmp_path / "project"
    write_files(
        project_dir=project,
        files={
            "sqlbuild_project.toml": 'name = "fulfilment"\nadapter = "duckdb"\n'
            'default_target = "development"\n\n[connection]\ndatabase = "warehouse.duckdb"\n\n'
            '[targets.development]\nschema = "main"\n',
            "sql/models/orders.sql": "MODEL (description 'Orders.');\nSELECT 1 AS order_id\n",
            **node_module_files(
                "python/nodes/plan/nodes.py", _HELD.format(hold=str(hold), release=str(release))
            ),
        },
    )
    log: Path = tmp_path / "location.log"
    with (
        snapshot_api(
            tmp_path / "control",
            server_arguments=("--password-origin", "https://control.example.com"),
        ) as api,
        location_process(
            [str(Path(sys.executable).with_name("sqb")), "--project-dir", str(project)]
            + ["location-worker", "serve", "--server", api.url, "--location-id", api.location_id]
            + ["--target", "development"],
            log,
            tmp_path / "location.stdout",
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": api.bearer},
        ) as served,
    ):
        _ = wait_for_generation(api, "development", 1, served, log)
        admin: dict[str, Any] = provision_person(
            tmp_path / "control", "create-user", "orders-admin"
        )
        location: JobSettingsLocation = JobSettingsLocation(
            api, project, served, log, served, log, person_login(api, admin["name"])
        )
        hold.touch()
        release.write_text("0.2.0")
        request_id: str = ask_work(location, test_case.kind)
        wait_for_step(location, test_case.kind, test_case.expected_step, request_id)
        held: float = time.monotonic() + test_case.limit_seconds + 10
        while time.monotonic() < held:
            assert work_pending(location, test_case.kind, request_id)
            time.sleep(2)
        hold.unlink()
        finished: dict[str, Any] = wait_for_finish(location, test_case.kind, request_id, 120)
        assert work_failure(test_case.kind, finished) is None, finished

        hold.touch()
        release.write_text("0.3.0")
        request_id = ask_work(location, test_case.kind)
        wait_for_step(location, test_case.kind, test_case.expected_step, request_id)
        os.kill(served.pid, signal.SIGSTOP)
        silent: float = time.monotonic()
        try:
            failed: dict[str, Any] = wait_for_finish(
                location, test_case.kind, request_id, test_case.limit_seconds + 30
            )
            elapsed: float = time.monotonic() - silent
        finally:
            os.kill(served.pid, signal.SIGCONT)
            hold.unlink()
        failure: str | None = work_failure(test_case.kind, failed)
        assert failure is not None and test_case.expected_failure in failure, failed
        assert test_case.limit_seconds - 5 <= elapsed <= test_case.limit_seconds + 15, elapsed
