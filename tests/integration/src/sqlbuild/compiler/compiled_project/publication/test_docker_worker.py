"""A published schedule executes in a real pinned container, not a mocked launcher."""

import json
import signal
import sqlite3
import sys
import time
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from functools import partial
from pathlib import Path
from threading import Event
from typing import Any
from uuid import UUID, uuid4, uuid5

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import duckshop_orchestration
from tests.integration.src.sqlbuild.compiler.compiled_project.publication import helpers
from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    ScheduledWorker,
    WorkerDeployment,
    WorkerExecutionTestCase,
    WorkerRestartTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.docker.helpers import (
    REQUIRES_DOCKER,
    docker_command,
    docker_deployment,
    lost_start_response,
    unreachable_api,
    wait_until_failed_kept,
    wait_until_removed,
    watched_worker_containers,
    worker_container,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    cancel_running_statement,
    location_process,
    running_statement,
    scheduled_worker,
    wait_for_launcher_health,
    wait_for_log,
    wait_for_log_count,
    wait_for_run,
    worker_result,
)


@REQUIRES_DOCKER
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "pinned container inherits project context but not privileged credentials",
            "WITH source(value) AS (VALUES ('37')) SELECT CAST(value AS BIGINT) AS amount FROM source",
            "SELECT amount FROM orders",
            "success",
            [(37,)],
            launcher="docker",
            files={
                "orchestration/jobs/annual_orders_job.toml": (
                    'name = "annual_orders_job"\ndescription = "Build orders."\nselect = "orders"\n'
                )
            },
        ),
        WorkerExecutionTestCase(
            "launcher defaults and job resources bound the worker, capped by max_memory",
            "SELECT 41 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(41,)],
            launcher="docker",
            files={**duckshop_orchestration("container_resources_orders")},
            launcher_settings={
                "run": {"memory": "768m", "cpus": 2, "pids": 256, "max_memory": "1g"}
            },
            expected_host_config={"Memory": 1 << 30, "NanoCpus": 500_000_000, "PidsLimit": 256},
        ),
        WorkerExecutionTestCase(
            "without max_memory a job cannot raise memory above its location container's",
            "SELECT 43 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(43,)],
            launcher="docker",
            files={**duckshop_orchestration("container_resources_orders")},
            expected_host_config={"Memory": 768 << 20, "NanoCpus": 500_000_000},
        ),
        WorkerExecutionTestCase(
            "container warehouse error retains failed node evidence",
            "WITH source(value) AS (VALUES ('invalid')) SELECT CAST(value AS BIGINT) AS amount FROM source",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "failed",
            [(0,)],
            launcher="docker",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_scheduled_docker_job_when_published_then_a_pinned_worker_executes_and_reports(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        assert worker.docker is not None
        with watched_worker_containers(worker.docker, worker.api.location_id) as seen:
            run: dict[str, Any] = worker_result(worker, test_case)
            assert run["status"] == test_case.expected_status, worker.log.read_text()
            name: str = f"sqlbuild-{worker.api.location_id}-{run['run_id']}"
            settled: Callable[[], None] = {
                "success": partial(wait_until_removed, worker.docker, name),
                "failed": partial(
                    wait_until_failed_kept, worker.docker, worker.api.location_id, run["run_id"]
                ),
            }[test_case.expected_status]
            settled()
        assert seen[name]["Image"] == worker.docker.image_id
        host: dict[str, Any] = seen[name]["HostConfig"]
        location: dict[str, Any] = json.loads(
            docker_command(
                worker.docker.socket,
                "inspect",
                "--format",
                "{{json .HostConfig}}",
                worker.docker.container,
            )
        )
        assert {key: host[key] for key in test_case.expected_host_config} == (
            test_case.expected_host_config
        )
        assert location["CapDrop"] and location["SecurityOpt"]
        assert (host["CapDrop"], host["SecurityOpt"]) == (
            location["CapDrop"],
            location["SecurityOpt"],
        )


@REQUIRES_DOCKER
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a failed container goes once its retention passes, and so does one an older version left",
            "WITH source(value) AS (VALUES ('invalid')) SELECT CAST(value AS BIGINT) AS amount FROM source",
            "",
            "failed",
            [],
            launcher="docker",
            launcher_settings={"failed_container_retention": "20s"},
        )
    ],
    ids=lambda case: case.description,
)
def test_given_finished_worker_containers_when_the_server_sweeps_then_only_its_settled_ones_go(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        assert worker.docker is not None
        socket: Path = worker.docker.socket
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        location: str = worker.api.location_id
        name: str = f"sqlbuild-{location}-{run['run_id']}"
        wait_until_failed_kept(worker.docker, location, run["run_id"])
        claim: str = str(uuid5(UUID(run["run_id"]), "run_claimed"))
        assert (
            docker_command(
                socket,
                "inspect",
                "--format",
                '{{index .Config.Labels "io.sqlbuild.claim-id"}}',
                name,
            )
            == claim
        )
        wait_until_removed(worker.docker, name, timeout=120)
        # An older version labelled its containers with the claim alone. Another location's
        # container of the same run stays, and so does this one while it still runs.
        older: tuple[str, ...] = ("--label", f"io.sqlbuild.claim-id={claim}")
        elsewhere: str = f"sqlbuild-{uuid4()}-{run['run_id']}"
        try:
            for container, seconds in ((elsewhere, "0"), (name, "300")):
                _ = docker_command(
                    socket,
                    "run",
                    "--detach",
                    "--name",
                    container,
                    *older,
                    "--volumes-from",
                    worker.docker.container,
                    "--entrypoint",
                    "/usr/bin/sleep",
                    worker.docker.image_id,
                    seconds,
                )
            # The server sweeps an idle location at least every 30 seconds.
            time.sleep(40)
            assert worker_container(worker.docker, location, run["run_id"])["Running"]
            _ = docker_command(socket, "stop", "--time", "0", name)
            wait_until_removed(worker.docker, name, timeout=120)
            assert docker_command(socket, "ps", "--all", "--quiet", "--filter", f"name={elsewhere}")
        finally:
            _ = docker_command(socket, "rm", "--force", elsewhere)


@REQUIRES_DOCKER
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "container refuses changed source before writing",
            "SELECT 23 AS amount",
            "",
            "failed",
            [],
            launcher="docker",
            files_after_publication={
                "sql/models/orders.sql": "MODEL (description 'Orders.', materialized table);\nSELECT 41 AS amount\n"
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_pinned_snapshot_when_container_source_drifts_then_no_warehouse_write_is_permitted(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        assert run["node_counts_json"] == {"not_run": 1}
        assert not (worker.project / "warehouse.duckdb").exists()
        assert worker.docker is not None
        name: str = f"sqlbuild-{worker.api.location_id}-{run['run_id']}"
        assert "node content differs" in docker_command(worker.docker.socket, "logs", name)
        # The worker fails the run before its container exits, so wait for the exit.
        assert docker_command(worker.docker.socket, "wait", name) == "1"
        assert (
            worker_container(worker.docker, worker.api.location_id, run["run_id"])["ExitCode"] == 1
        )
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)


@REQUIRES_DOCKER
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "Docker cancellation stops an active warehouse statement",
            "SELECT sum(sin(value)) AS amount FROM range(10000000000) t(value)",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "cancelled",
            [(0,)],
            launcher="docker",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_executing_container_when_cancelled_then_the_statement_stops_before_claim_release(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        cancel_running_statement(worker)
        run: dict[str, Any] = worker_result(worker, test_case)
        assert run["status"] == test_case.expected_status, worker.log.read_text()


@REQUIRES_DOCKER
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "killed Docker worker preserves its physical exit code",
            "SELECT sum(sin(value)) AS amount FROM range(10000000000) t(value)",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "failed",
            [(0,)],
            launcher="docker",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_executing_container_when_killed_then_the_monitor_records_exit_and_releases_claims(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        active: dict[str, Any] = running_statement(worker)
        assert worker.docker is not None
        name: str = f"sqlbuild-{worker.api.location_id}-{active['run_id']}"
        _ = docker_command(worker.docker.socket, "kill", "--signal", "KILL", name)
        run: dict[str, Any] = worker_result(worker, test_case)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        assert (
            worker_container(worker.docker, worker.api.location_id, run["run_id"])["ExitCode"]
            == 137
        )
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute(
                "SELECT json_extract(payload, '$.change.change.exit_code') FROM recall_events "
                "WHERE event_type='run_terminated'"
            ).fetchone() == (137,)


@REQUIRES_DOCKER
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "an unreachable Docker API degrades the launcher and the server manages its worker after",
            "SELECT sum(sin(value)) AS amount FROM range(10000000000) t(value)",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "cancelled",
            [(0,)],
            launcher="docker",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_unreachable_docker_api_when_a_worker_runs_then_the_server_stays_up_degraded(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    outage: Event = Event()

    @contextmanager
    def deployment(directory: Path, executable: str) -> Iterator[WorkerDeployment]:
        with docker_deployment(directory, executable) as actual:
            assert actual.docker is not None
            with unreachable_api(directory, actual.docker.socket, outage) as proxy:
                yield actual._replace(configuration=actual.configuration | {"socket": str(proxy)})

    monkeypatch.setattr(helpers, "docker_deployment", deployment)
    with scheduled_worker(tmp_path, monkeypatch, test_case, embedded_server=True) as worker:
        _ = running_statement(worker)
        outage.set()
        # The server keeps retrying, with back-off, instead of exiting.
        _ = wait_for_log_count(
            worker.process, worker.log, "Sandbox worker unavailable; the scheduler retries", 3
        )
        degraded: dict[str, Any] = wait_for_launcher_health(worker.process, worker.log, "degraded")
        assert degraded["reason"].startswith(
            "sandbox worker unavailable: the Docker API request failed"
        ), degraded
        outage.clear()
        recovered: dict[str, Any] = wait_for_launcher_health(worker.process, worker.log, "healthy")
        assert recovered["since"] > degraded["since"], (degraded, recovered)
        cancel_running_statement(worker)
        run: dict[str, Any] = worker_result(worker, test_case)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        assert worker.process.poll() is None, worker.log.read_text()


@REQUIRES_DOCKER
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a run due during a Docker API outage waits queued and runs once the API answers",
            "SELECT 41 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(41,)],
            launcher="docker",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_unreachable_docker_api_when_a_run_is_due_then_it_waits_queued_instead_of_failing(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    outage: Event = Event()
    outage.set()

    @contextmanager
    def deployment(directory: Path, executable: str) -> Iterator[WorkerDeployment]:
        with docker_deployment(directory, executable) as actual:
            assert actual.docker is not None
            with unreachable_api(directory, actual.docker.socket, outage) as proxy:
                yield actual._replace(configuration=actual.configuration | {"socket": str(proxy)})

    monkeypatch.setattr(helpers, "docker_deployment", deployment)
    with scheduled_worker(tmp_path, monkeypatch, test_case, embedded_server=True) as worker:
        _ = wait_for_log_count(
            worker.process, worker.log, "Sandbox worker unavailable; the scheduler retries", 3
        )
        _ = wait_for_launcher_health(worker.process, worker.log, "degraded")
        with sqlite3.connect(worker.control_store) as control:
            # The scheduled run is due but never claimed into the outage.
            assert control.execute("SELECT status FROM sqb_runs").fetchall() == [("queued",)]
            assert control.execute(
                "SELECT COUNT(*) FROM recall_events WHERE event_type IN "
                "('run_launched','run_launch_failed','platform_launch_failed')"
            ).fetchone() == (0,)
        outage.clear()
        run: dict[str, Any] = worker_result(worker, test_case)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        _ = wait_for_launcher_health(worker.process, worker.log, "healthy")
        assert worker.process.poll() is None, worker.log.read_text()


@REQUIRES_DOCKER
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerRestartTestCase(
            "graceful scheduler restart retains the executing container",
            "SELECT sum(sin(value)) AS amount FROM range(10000000000) t(value)",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "cancelled",
            [(0,)],
            launcher="docker",
            shutdown_signal=signal.SIGTERM,
            expected_scheduler_exit=0,
        ),
        WorkerRestartTestCase(
            "abrupt scheduler death retains the executing container",
            "SELECT sum(sin(value)) AS amount FROM range(10000000000) t(value)",
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "cancelled",
            [(0,)],
            launcher="docker",
            shutdown_signal=signal.SIGKILL,
            expected_scheduler_exit=-signal.SIGKILL,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_executing_container_when_scheduler_restarts_then_the_same_worker_is_adopted_without_relaunch(
    test_case: WorkerRestartTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        active: dict[str, Any] = running_statement(worker)
        assert worker.docker is not None
        before: dict[str, object] = worker_container(
            worker.docker, worker.api.location_id, active["run_id"]
        )
        worker.process.send_signal(test_case.shutdown_signal)
        assert worker.process.wait(timeout=10) == test_case.expected_scheduler_exit, (
            worker.log.read_text()
        )
        assert worker_container(worker.docker, worker.api.location_id, active["run_id"])["Running"]
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (1,)
        log: Path = tmp_path / "replacement-scheduler.log"
        with location_process(
            [
                str(Path(sys.executable).with_name("sqb")),
                "scheduler",
                "--database-env",
                "SQLBUILD_SCHEDULER_TEST_STORE",
                "--config",
                str(tmp_path / "server.toml"),
            ],
            log,
            tmp_path / "replacement-scheduler.stdout",
        ) as process:
            replacement: ScheduledWorker = worker._replace(process=process, log=log)
            wait_for_log(process, log, "Run process supervision recovered for run", timeout=45)
            assert (
                worker_container(worker.docker, worker.api.location_id, active["run_id"])["Pid"]
                == before["Pid"]
            )
            cancel_running_statement(replacement)
            run: dict[str, Any] = worker_result(replacement, test_case)
            assert run["status"] == test_case.expected_status, log.read_text()
            with sqlite3.connect(worker.control_store) as control:
                assert control.execute(
                    "SELECT count(*) FROM recall_events WHERE event_type='run_claimed'"
                ).fetchone() == (1,)


@REQUIRES_DOCKER
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a lost start answer while the container API can't inspect the worker's container",
            "SELECT 37 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(37,)],
            launcher="docker",
            launcher_settings={"launch_retry": {"initial_delay_seconds": 60, "jitter": False}},
            store_setup=(
                "CREATE TRIGGER reject_launch_observation BEFORE INSERT ON recall_events "
                "WHEN NEW.event_type='platform_launch_failed' "
                "BEGIN SELECT RAISE(ABORT,'synthetic observation outage'); END;"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_lost_docker_start_response_when_the_worker_finishes_then_the_scheduler_keeps_its_result_and_watches_the_container_until_it_can_see_it_stopped(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    inspection: Event = Event()
    inspected: list[str] = []

    @contextmanager
    def deployment(directory: Path, executable: str) -> Iterator[WorkerDeployment]:
        with docker_deployment(directory, executable) as actual:
            assert actual.docker is not None
            with lost_start_response(
                directory, actual.docker.socket, inspection, inspected
            ) as proxy:
                yield actual._replace(configuration=actual.configuration | {"socket": str(proxy)})

    monkeypatch.setattr(helpers, "docker_deployment", deployment)
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        run: dict[str, Any] = worker_result(worker, test_case)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        wait_for_log(
            worker.process, worker.log, "Sandbox worker unavailable; the scheduler retries"
        )
        with sqlite3.connect(worker.control_store) as control:
            ended: list[tuple[Any, ...]] = control.execute("SELECT * FROM sqb_runs").fetchall()
            launch_events: str = (
                "SELECT event_type FROM recall_events WHERE event_type IN "
                "('run_launch_retrying','run_launch_failed','platform_launch_failed') "
                "ORDER BY storage_id"
            )
            assert control.execute(launch_events).fetchall() == [("run_launch_retrying",)]
            time.sleep(1.2)
            assert worker.process.poll() is None, worker.log.read_text()
            assert control.execute("SELECT * FROM sqb_runs").fetchall() == ended
            inspection.set()
            deadline: float = time.monotonic() + 30
            while not inspected:
                assert worker.process.poll() is None, worker.log.read_text()
                assert time.monotonic() < deadline, worker.log.read_text()
                time.sleep(0.05)
            time.sleep(1.2)
            assert worker.process.poll() is None, worker.log.read_text()
            assert control.execute("SELECT * FROM sqb_runs").fetchall() == ended
            assert control.execute(launch_events).fetchall() == [("run_launch_retrying",)]
            assert control.execute("SELECT COUNT(*) FROM sqb_write_claims").fetchone() == (0,)
        assert worker.docker is not None
        wait_until_removed(worker.docker, f"sqlbuild-{worker.api.location_id}-{run['run_id']}")
