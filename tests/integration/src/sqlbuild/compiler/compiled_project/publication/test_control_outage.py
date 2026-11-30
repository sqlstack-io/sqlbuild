"""A worker keeps building while its control server is down, then delivers every change in order."""

import time
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication import helpers
from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    ControlOutageTestCase,
    ScheduledWorker,
    SnapshotApi,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    ControlRelay,
    control_database,
    control_query,
    scheduled_worker,
    wait_for_log,
    wait_for_run,
)
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

_HELD: str = '''\
import time
from pathlib import Path

from sqlbuild.assets import AssetContext, asset
from sqlbuild.discovery import Discovered, Item, discover
from sqlbuild.refs import model

DIRECTORY = Path({directory!r})


@discover
def fulfilment_plan() -> Discovered:
    """The orders to fulfil."""
    return Discovered(items=[Item(id=f"{{n:03d}}") for n in range({items})], max_parallel=16)


@asset(for_each=fulfilment_plan, depends_on=model("orders"))
def fulfil(ctx: AssetContext) -> None:
    """Wait for the release, then print one line."""
    while not (DIRECTORY / "release").exists():
        time.sleep(0.02)
    print(f"fulfilled {{ctx.discovered.item}}")
    (DIRECTORY / f"{{ctx.discovered.item}}.done").touch()
'''

# The most batch requests a run of a few hundred nodes makes beyond one per 200 changes: its start,
# the orders model and the first items, each sent within a quarter second of being made.
_BATCH_OVERHEAD: int = 10


def _execution(test_case: ControlOutageTestCase, directory: Path) -> WorkerExecutionTestCase:
    return WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 1 AS amount",
        warehouse_query="",
        expected_status="success",
        expected_rows=[],
        files=node_module_files(
            "python/nodes/fulfil.py", _HELD.format(directory=str(directory), items=test_case.items)
        ),
        default_job_files={
            "orchestration/jobs/annual_orders_job.toml": (
                'name = "annual_orders_job"\n'
                'description = "Fulfil the orders."\n'
                'select = "orders fulfil"\n'
                'schedule = { cron = "0 0 * * *", timezone = "UTC", '
                'starts_at = "2000-01-01T00:00:00Z" }\n'
            )
        },
    )


@contextmanager
def _relayed(monkeypatch: pytest.MonkeyPatch) -> Iterator[list[ControlRelay]]:
    """Reach the control server, from the location and its workers, through a relay."""
    relays: list[ControlRelay] = []
    original = helpers.snapshot_api

    @contextmanager
    def relayed(directory: Path, **options: Any) -> Iterator[SnapshotApi]:
        with original(directory, **options) as api:
            relay: ControlRelay = ControlRelay(api.url)
            relays.append(relay)
            try:
                yield api._replace(url=relay.url)
            finally:
                relay.down()

    monkeypatch.setattr(helpers, "snapshot_api", relayed)
    yield relays


def _outage_during_the_build(
    test_case: ControlOutageTestCase,
    place: tuple[Path, str],
    relay: ControlRelay,
    worker: ScheduledWorker,
) -> None:
    """Take the server down while the items wait, then let every item finish while it is down."""
    directory, database = place
    deadline: float = time.monotonic() + 60
    while not control_query(
        database,
        "SELECT 1 FROM sqb_run_nodes WHERE node_key LIKE ? AND status='running'",
        "asset:fulfil[%",
    ):
        assert worker.process.poll() is None, worker.log.read_text()
        assert time.monotonic() < deadline, worker.log.read_text()
        time.sleep(0.05)
    relay.down()
    (directory / "release").touch()
    while len(list(directory.glob("*.done"))) < test_case.items:
        assert time.monotonic() < deadline, worker.log.read_text()
        time.sleep(0.05)


@pytest.mark.parametrize(
    "test_case",
    [
        ControlOutageTestCase(
            "SQLite: ten seconds down", backend="sqlite", items=300, held_seconds=10
        ),
        ControlOutageTestCase(
            "PostgreSQL: ten seconds down", backend="postgres", items=300, held_seconds=10
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_the_control_server_down_mid_build_when_it_returns_then_the_run_succeeds_with_every_change_and_line(
    test_case: ControlOutageTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with (
        control_database(test_case.backend) as url,
        _relayed(monkeypatch) as relays,
        scheduled_worker(
            tmp_path, monkeypatch, _execution(test_case, tmp_path), database_url=url
        ) as worker,
    ):
        database: str = url or f"sqlite://{worker.control_store}"
        _outage_during_the_build(test_case, (tmp_path, database), relays[0], worker)
        time.sleep(test_case.held_seconds)
        before: int = relays[0].requests["events/batches"]
        relays[0].up()
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        nodes: int = test_case.items + 1
        assert (run["status"], run["node_counts_json"]) == ("success", {"success": nodes}), (
            worker.log.read_text()[-4000:]
        )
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
        # run as a whole sends about one request per 200 changes, counted, never timed.
        (changes,) = control_query(
            database,
            "SELECT count(*) FROM recall_events WHERE run_id=? "
            "AND event_type IN ('run_node_started','run_node_finished','run_claims_released')",
            run["run_id"],
        )[0]
        after: int = relays[0].requests["events/batches"] - before
        assert after <= changes // 200 + 3, (after, changes)
        assert relays[0].requests["events/batches"] <= nodes // 200 + _BATCH_OVERHEAD, relays[
            0
        ].requests
        assert relays[0].requests["events"] <= 1, relays[0].requests


@pytest.mark.parametrize(
    "test_case",
    [ControlOutageTestCase("SQLite: down past a 3s grace", backend="sqlite", items=20, grace="3s")],
    ids=lambda case: case.description,
)
def test_given_the_control_server_down_past_the_grace_period_when_a_worker_builds_then_it_stops_naming_the_outage_and_keeps_its_output(
    test_case: ControlOutageTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    assert test_case.grace is not None
    monkeypatch.setenv("SQLBUILD_WORKER_CONTROL_GRACE", test_case.grace)
    with (
        _relayed(monkeypatch) as relays,
        scheduled_worker(tmp_path, monkeypatch, _execution(test_case, tmp_path)) as worker,
    ):
        database: str = f"sqlite://{worker.control_store}"
        _outage_during_the_build(test_case, (tmp_path, database), relays[0], worker)
        wait_for_log(
            worker.process,
            worker.log,
            "Run stopped: the worker stopped reporting its run: the control server was "
            "unreachable for 3s, the worker's grace period (SQLBUILD_WORKER_CONTROL_GRACE)",
            timeout=60,
        )
        relays[0].up()
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == "failed", worker.log.read_text()[-4000:]
        assert "Traceback" not in worker.log.read_text(), worker.log.read_text()[-4000:]
        kept: list[Path] = [
            path
            for path in (tmp_path / "project").rglob("*")
            if path.is_file() and b"fulfilled 000" in path.read_bytes()
        ]
        assert kept, worker.log.read_text()[-4000:]
