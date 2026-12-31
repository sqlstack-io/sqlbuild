"""A worker keeps building while its control server is down, then delivers every change in order;
it stops itself before the server would give its run to anyone else."""

import json
import time
from datetime import datetime
from pathlib import Path
from typing import Any
from urllib.request import Request, urlopen

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    CalendarRefreshTestCase,
    ControlOutageTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    DISCOVERY_NODES,
    ControlRelay,
    bearer_headers,
    calendar_location,
    control_database,
    control_query,
    held_items_execution,
    location_process,
    outage_during_the_build,
    relayed_control,
    restart_calendar,
    scheduled_worker,
    wait_for_generation,
    wait_for_log,
    wait_for_run,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

# The most batch requests a run of a few hundred nodes makes beyond one per node start made while
# the server answers, which waits for the server, and one per 200 other changes; it also covers
# items that start while the server goes down.
_BATCH_OVERHEAD: int = 10


@pytest.mark.parametrize(
    "test_case",
    [
        CalendarRefreshTestCase("SQLite", "America/New_York", "sqlite"),
        CalendarRefreshTestCase("PostgreSQL", "UTC", "postgres"),
    ],
    ids=lambda case: case.description,
)
def test_given_an_exhausted_calendar_when_the_location_restarts_then_the_missed_tick_runs_once(
    test_case: CalendarRefreshTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with restart_calendar(test_case, tmp_path, monkeypatch) as (_, _, first):
        assert (
            test_case.expected_timezone
            in first["documents"]["calendar_renewals"]["order_reporting_job"]["callback"]
        )


@pytest.mark.parametrize(
    "test_case",
    [
        CalendarRefreshTestCase("SQLite", "America/New_York", "sqlite"),
        CalendarRefreshTestCase("PostgreSQL", "UTC", "postgres"),
    ],
    ids=lambda case: case.description,
)
def test_given_an_exhausted_calendar_when_discovery_runs_again_then_only_changed_items_republish(
    test_case: CalendarRefreshTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    items: Path = tmp_path / "items.txt"
    items.write_text("pick")
    write_files(
        project_dir=tmp_path / "project",
        files=node_module_files(
            "python/nodes/plan/nodes.py", DISCOVERY_NODES.format(items=str(items))
        ),
    )
    with restart_calendar(test_case, tmp_path, monkeypatch) as (api, arguments, first):
        assert "asset:fulfil[pick]" in first["nodes"]
        assert (
            test_case.expected_timezone
            in first["documents"]["calendar_renewals"]["order_reporting_job"]["callback"]
        )
        items.write_text("pack")
        log: Path = tmp_path / "changed.log"
        with location_process(arguments, log, tmp_path / "changed") as process:
            changed: dict[str, Any] = wait_for_generation(api, "development", 2, process, log)
            assert "asset:fulfil[pack]" in changed["nodes"]
            assert "asset:fulfil[pick]" not in changed["nodes"]


@pytest.mark.parametrize(
    "test_case",
    [
        CalendarRefreshTestCase("SQLite", "America/New_York", "sqlite"),
        CalendarRefreshTestCase("PostgreSQL", "UTC", "postgres"),
    ],
    ids=lambda case: case.description,
)
def test_given_a_calendar_request_when_the_provider_changes_then_the_old_generation_rejects_new_dates(
    test_case: CalendarRefreshTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    log: Path = tmp_path / "location.log"
    with (
        relayed_control(monkeypatch) as relays,
        calendar_location(test_case, tmp_path, monkeypatch) as (
            api,
            database,
            arguments,
            scheduler,
        ),
        location_process(arguments, log, tmp_path / "first") as process,
    ):
        first: dict[str, Any] = wait_for_generation(api, "development", 1, process, log)
        provider: Path = tmp_path / "project/python/providers/fulfillment.py"
        assert (
            test_case.expected_timezone
            in first["documents"]["calendar_renewals"]["order_reporting_job"]["callback"]
        )
        relays[0].calendar_edits.append(provider)
        deadline: float = time.monotonic() + 30
        while not (
            results := control_query(
                database,
                "SELECT failure FROM sqb_calendar_results WHERE snapshot_id=? AND outcome!='activated' ORDER BY completed_at",
                first["record"]["snapshot_id"],
            )
        ):
            assert (
                process.poll() is None and scheduler.poll() is None and time.monotonic() < deadline
            ), log.read_text()
            time.sleep(0.1)
        assert "seconds=offset+1" in provider.read_text()
        assert results[0] == ("source_unavailable",)


@pytest.mark.parametrize(
    "test_case",
    [
        ControlOutageTestCase(
            "SQLite: ten seconds down",
            backend="sqlite",
            items=300,
            expected_status="success",
            held_seconds=10,
        ),
        ControlOutageTestCase(
            "PostgreSQL: ten seconds down",
            backend="postgres",
            items=300,
            expected_status="success",
            held_seconds=10,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_the_control_server_down_mid_build_when_it_returns_then_the_run_succeeds_with_every_change_and_line(
    test_case: ControlOutageTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with (
        control_database(test_case.backend) as url,
        relayed_control(monkeypatch) as relays,
        scheduled_worker(
            tmp_path,
            monkeypatch,
            held_items_execution(test_case.description, tmp_path, test_case.items),
            database_url=url,
        ) as worker,
    ):
        relay: ControlRelay = relays[0]
        database: str = url or f"sqlite://{worker.control_store}"
        started_while_up: int = 1 + outage_during_the_build(
            (tmp_path, test_case.items), relay, worker
        )
        time.sleep(test_case.held_seconds)
        # The run page stops a silent run's clock at its last heartbeat, which the outage froze.
        with urlopen(
            Request(
                f"{relay.server_url}/api/locations/{worker.api.location_id}/targets/development/runs",
                headers={**bearer_headers(worker.api.bearer)},
            ),
            timeout=5,
        ) as response:
            (silent,) = json.load(response)["runs"]
        assert silent["status"] in {"running", "unresponsive"}, silent
        assert datetime.fromisoformat(silent["last_heartbeat_at"]) <= relay.down_since, silent
        before: int = relay.requests["events/batches"]
        relay.up()
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        nodes: int = test_case.items + 1
        assert (run["status"], run["node_counts_json"]) == (
            test_case.expected_status,
            {test_case.expected_status: nodes},
        ), worker.log.read_text()[-4000:]
        lines: dict[str, int] = dict(
            control_query(
                database,
                "SELECT node_key, line_count FROM sqb_run_output_streams "
                "WHERE run_id=? AND stream='stdout' AND node_key LIKE ?",
                run["run_id"],
                "asset:fulfil[%",
            )
        )
        assert lines == {f"asset:fulfil[{n:03d}]": 1 for n in range(test_case.items)}
        assert control_query(
            database,
            "SELECT dropped_bytes, omitted_bytes FROM sqb_run_output WHERE run_id=?",
            run["run_id"],
        ) == [(0, 0)]
        # Every change queued while the server was down arrives in a few full batches, and the
        # run as a whole sends one request per node start made while the server answered, plus
        # about one per 200 other changes, counted, never timed.
        (changes,) = control_query(
            database,
            "SELECT count(*) FROM recall_events WHERE run_id=? "
            "AND event_type IN ('run_node_started','run_node_finished','run_claims_released')",
            run["run_id"],
        )[0]
        after: int = relay.requests["events/batches"] - before
        assert after <= changes // 200 + 3, (after, changes)
        assert (
            relay.requests["events/batches"] <= started_while_up + nodes // 200 + _BATCH_OVERHEAD
        ), (relay.requests, started_while_up)
        assert relay.requests["events"] <= 1, relay.requests
        assert run["last_heartbeat_at"] is None, run


@pytest.mark.parametrize(
    "test_case",
    [
        ControlOutageTestCase(
            "SQLite: down past a 3s grace",
            backend="sqlite",
            items=20,
            expected_status="failed",
            grace="3s",
            expected_log=(
                "Run stopped: the run process stopped reporting its run: the control server was "
                "unreachable for 3s, the run process's grace period (SQLBUILD_RUN_PROCESS_CONTROL_GRACE)"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_the_control_server_down_past_the_grace_period_when_a_worker_builds_then_it_stops_naming_the_outage_and_keeps_its_output(
    test_case: ControlOutageTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("SQLBUILD_RUN_PROCESS_CONTROL_GRACE", test_case.grace)
    with (
        relayed_control(monkeypatch) as relays,
        scheduled_worker(
            tmp_path,
            monkeypatch,
            held_items_execution(test_case.description, tmp_path, test_case.items),
        ) as worker,
    ):
        _ = outage_during_the_build((tmp_path, test_case.items), relays[0], worker)
        wait_for_log(worker.process, worker.log, test_case.expected_log, timeout=60)
        # The worker has exited by now; only then may the server end its run and free its claims.
        relays[0].up()
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()[-4000:]
        assert "Traceback" not in worker.log.read_text(), worker.log.read_text()[-4000:]
        kept: str = "".join(
            path.read_text() for path in (tmp_path / "project/logs").glob("*/*/stdout.log")
        )
        assert "fulfilled 000" in kept, worker.log.read_text()[-4000:]


@pytest.mark.parametrize(
    "test_case",
    [
        ControlOutageTestCase(
            "SQLite: a grace period past the server's silence limit",
            backend="sqlite",
            items=3,
            expected_status="failed",
            grace="9m",
            expected_log=(
                'SQLBUILD_RUN_PROCESS_CONTROL_GRACE is "9m"; set a duration from 1s to 8m, such as '
                '"5m", so the run process stops itself before the server stops a run process it hasn\'t '
                "heard from for 10m"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_grace_period_the_server_could_outlast_when_a_worker_starts_then_it_refuses_before_any_write(
    test_case: ControlOutageTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("SQLBUILD_RUN_PROCESS_CONTROL_GRACE", test_case.grace)
    (tmp_path / "release").touch()
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        held_items_execution(test_case.description, tmp_path, test_case.items),
    ) as worker:
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert (run["status"], run["status_reason"]) == (
            test_case.expected_status,
            test_case.expected_log,
        ), worker.log.read_text()[-4000:]
        assert list(tmp_path.glob("*.started")) == []
        assert control_query(
            f"sqlite://{worker.control_store}",
            "SELECT count(*) FROM sqb_run_nodes WHERE run_id=? AND started_at IS NOT NULL",
            run["run_id"],
        ) == [(0,)]
