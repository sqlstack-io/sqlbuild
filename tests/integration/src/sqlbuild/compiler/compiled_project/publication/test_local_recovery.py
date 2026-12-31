"""A replacement Linux dev scheduler retains physical ownership of surviving local workers."""

import json
import os
import re
import signal
import sqlite3
import sys
import time
from contextlib import suppress
from datetime import UTC, datetime
from pathlib import Path
from types import ModuleType
from typing import Any
from urllib.parse import quote
from urllib.request import Request, urlopen
from uuid import UUID, uuid5

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import duckshop_orchestration
from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    LostRunTakeoverTestCase,
    LostWorkerTestCase,
    ScheduledWorker,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    cancel_running_statement,
    location_process,
    queue_job_run,
    running_statement,
    scheduled_worker,
    wait_for_interpreter,
    wait_for_log,
    wait_for_run,
    worker_result,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_headers,
    person_login,
    provision_person,
)
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

fcntl: ModuleType = pytest.importorskip("fcntl")


_HELD_UNTIL_KILLED: str = '''\
import os
import time
from pathlib import Path

from sqlbuild.assets import AssetContext, asset
from sqlbuild.refs import model

DIRECTORY = Path({directory!r})


@asset(depends_on=model("orders"))
def fulfil(ctx: AssetContext) -> None:
    """Say which process builds this, then hold until that process is killed."""
    (DIRECTORY / "worker.pid.partial").write_text(str(os.getpid()))
    (DIRECTORY / "worker.pid.partial").rename(DIRECTORY / "worker.pid")
    time.sleep(120)
'''

_LOADER_HELD_ON_FIRST_LOAD: str = '''\
import os
import time
from pathlib import Path

from sqlbuild.loaders import loader

DIRECTORY = Path({directory!r})


@loader(write_strategy="replace")
def raw_held(ctx):
    """On the first load, say which process loads this and hold until it is killed."""
    if not (DIRECTORY / "held").exists():
        (DIRECTORY / "held").write_text("")
        (DIRECTORY / "worker.pid.partial").write_text(str(os.getpid()))
        (DIRECTORY / "worker.pid.partial").rename(DIRECTORY / "worker.pid")
        time.sleep(120)
    return []
'''

_RECORDED_CANCEL: str = '''\
from pathlib import Path

from sqlbuild.adapter.contract.classes.duckdb_backed_adapter import DuckDbBackedAdapter
from sqlbuild.adapter.contract.models import RunStatementsCancellation

_CANCEL = DuckDbBackedAdapter.cancel_run_statements


def _recorded(self, *, connection, run_id, principal, untagged_statements):
    """Record each run whose statements are looked for, then answer for the warehouse."""
    with (Path({directory!r}) / "cancelled").open("a") as cancelled:
        cancelled.write(run_id + "\\n")
    return {answer}


DuckDbBackedAdapter.cancel_run_statements = _recorded
'''

_CONFIRMED: str = (
    "_CANCEL(self, connection=connection, run_id=run_id, principal=principal, "
    "untagged_statements=untagged_statements)"
)

_UNCONFIRMED: str = (
    "RunStatementsCancellation(confirmed=False, "
    "reason=f\"can't confirm run {run_id}'s statements stopped: this warehouse can't find them\")"
)

_LOADER_HELD_UNTIL_KILLED: str = '''\
import os
import time
from pathlib import Path

from sqlbuild.loaders import loader

DIRECTORY = Path({directory!r})


@loader(write_strategy="replace")
def stage_held(ctx):
    """Say which process stages this, then hold until that process is killed."""
    (DIRECTORY / "worker.pid.partial").write_text(str(os.getpid()))
    (DIRECTORY / "worker.pid.partial").rename(DIRECTORY / "worker.pid")
    time.sleep(120)
    return []


@loader(write_strategy="replace", depends_on=[stage_held])
def raw_held(ctx):
    """Load what stage_held staged."""
    return []
'''

_HELD_SOURCE: str = (
    "sources:\n  - name: raw_held\n    description: Orders loaded after stage_held.\n"
    "    managed: true\n    columns:\n      - name: order_id\n        type: BIGINT\n"
)


@pytest.mark.skipif(sys.platform != "linux", reason="Linux inherited-lock and pidfd recovery")
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "scheduler SIGKILL does not orphan a running local warehouse statement",
            Path(
                "benchmarks/duckshop/edge_cases/orchestration/local_worker_recovery.sql"
            ).read_text(),
            "SELECT count(*) FROM duckdb_tables() WHERE table_name = 'orders'",
            "cancelled",
            [(0,)],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_running_local_worker_when_scheduler_dies_then_restart_adopts_and_cancels_without_relaunch(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        active: dict[str, Any] = running_statement(worker)
        with sqlite3.connect(worker.control_store) as control:
            claim_id: str = control.execute(
                "SELECT worker_instance FROM sqb_runs WHERE run_id=?", (active["run_id"],)
            ).fetchone()[0]
        lock: Path = worker.project / ".sqlbuild/workers" / f"{claim_id}.lock"
        with lock.open("rb") as ownership:
            with pytest.raises(BlockingIOError):
                fcntl.flock(ownership, fcntl.LOCK_EX | fcntl.LOCK_NB)
            worker.process.kill()
            assert worker.process.wait(timeout=10) == -signal.SIGKILL
            with pytest.raises(BlockingIOError):
                fcntl.flock(ownership, fcntl.LOCK_EX | fcntl.LOCK_NB)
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
                with sqlite3.connect(worker.control_store) as control:
                    assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (
                        1,
                    )
                cancel_running_statement(replacement)
                run: dict[str, Any] = worker_result(replacement, test_case)
                assert run["status"] == test_case.expected_status, log.read_text()
                with sqlite3.connect(worker.control_store) as control:
                    assert control.execute(
                        "SELECT count(*) FROM recall_events WHERE event_type='run_claimed'"
                    ).fetchone() == (1,)
                deadline: float = time.monotonic() + 10
                while True:
                    try:
                        fcntl.flock(ownership, fcntl.LOCK_EX | fcntl.LOCK_NB)
                        break
                    except BlockingIOError:
                        assert time.monotonic() < deadline, log.read_text()
                        time.sleep(0.02)


@pytest.mark.skipif(sys.platform != "linux", reason="Linux inherited-lock and pidfd recovery")
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "successive supervisor crashes retain a stopped child's claim until publication commits",
            "SELECT 23 AS amount",
            "",
            "failed",
            [],
            launcher="uncooperative",
            job_concurrency_limits={"orders_limit": 1},
            files={
                **duckshop_orchestration("local_recovery_orders"),
            },
            store_setup=Path(
                "benchmarks/duckshop/edge_cases/orchestration/local_recovery_publication_fault.sql"
            ).read_text(),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_unstarted_orphan_when_recovery_publication_fails_then_claims_wait_for_physical_exit_and_commit(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        pid: int = wait_for_interpreter(worker.process, worker.project / "worker.pid", worker.log)
        active: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, pending=frozenset({"queued"})
        )
        assert active["status"] == "launched"
        claims: tuple[str, ...] = (
            "SELECT * FROM sqb_write_claims",
            "SELECT * FROM sqb_concurrency_slots",
            "SELECT run_id, worker_instance, container_id, claimed_at, last_heartbeat_at "
            "FROM sqb_runs WHERE worker_instance IS NOT NULL",
        )
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute(
                "SELECT group_key, run_id FROM sqb_concurrency_slots"
            ).fetchall() == [
                (f"{worker.api.location_id}/development/orders_limit", active["run_id"]),
                (
                    f"file:{worker.api.location_id}:{(worker.project / 'warehouse.duckdb').resolve()}",
                    active["run_id"],
                ),
            ]
            retained: dict[str, list[tuple[Any, ...]]] = {
                claim: control.execute(claim).fetchall() for claim in claims
            }
            request: tuple[Any, ...] = control.execute(
                "SELECT request_json FROM sqb_runs"
            ).fetchone()
            claim_id: str = control.execute(
                "SELECT worker_instance FROM sqb_runs WHERE worker_instance IS NOT NULL"
            ).fetchone()[0]
        arguments: list[str] = [
            str(Path(sys.executable).with_name("sqb")),
            "scheduler",
            "--database-env",
            "SQLBUILD_SCHEDULER_TEST_STORE",
            "--config",
            str(tmp_path / "server.toml"),
        ]
        handle: int = os.pidfd_open(pid)
        try:
            worker.process.kill()
            assert worker.process.wait(timeout=10) == -signal.SIGKILL
            log: Path = tmp_path / "replacement-scheduler.log"
            with location_process(
                arguments,
                log,
                tmp_path / "replacement-scheduler.stdout",
            ) as process:
                wait_for_log(process, log, "Run process supervision recovered for run", timeout=45)
                signal.pidfd_send_signal(handle, 0)
                with sqlite3.connect(worker.control_store) as control:
                    assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (
                        1,
                    )
                    assert control.execute("SELECT status FROM sqb_runs").fetchone() == (
                        "launched",
                    )
                signal.pidfd_send_signal(handle, signal.SIGKILL)
                wait_for_log(process, log, "Retrying run process shutdown publication")
                assert process.poll() is None, log.read_text()
                assert "Run process launched for run" not in log.read_text()
                with sqlite3.connect(worker.control_store) as control:
                    assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (
                        1,
                    )
                    assert {
                        claim: control.execute(claim).fetchall() for claim in claims
                    } == retained
                    assert control.execute(
                        "SELECT count(*) FROM recall_events WHERE event_type='run_terminated'"
                    ).fetchone() == (0,)
                process.kill()
                assert process.wait(timeout=10) == -signal.SIGKILL
            log = tmp_path / "second-replacement-scheduler.log"
            with location_process(
                arguments, log, tmp_path / "second-replacement-scheduler.stdout"
            ) as process:
                wait_for_log(process, log, "Run process supervision recovered for run", timeout=45)
                wait_for_log(process, log, "Retrying run process shutdown publication")
                assert process.poll() is None, log.read_text()
                assert "Run process launched for run" not in log.read_text()
                assert int((worker.project / "worker.pid").read_text()) == pid
                with sqlite3.connect(worker.control_store) as control:
                    assert {
                        claim: control.execute(claim).fetchall() for claim in claims
                    } == retained
                    assert (
                        control.execute("SELECT request_json FROM sqb_runs").fetchone() == request
                    )
                    assert control.execute(
                        "SELECT count(*) FROM recall_events WHERE event_type='run_terminated'"
                    ).fetchone() == (0,)
                lock: Path = worker.project / ".sqlbuild/workers" / f"{claim_id}.lock"
                with lock.open("rb") as ownership:
                    with pytest.raises(BlockingIOError):
                        fcntl.flock(ownership, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    with sqlite3.connect(worker.control_store) as control:
                        _ = control.execute("DROP TRIGGER reject_terminal")
                    assert process.wait(timeout=10) != 0, log.read_text()
                    fcntl.flock(ownership, fcntl.LOCK_EX | fcntl.LOCK_NB)
                with sqlite3.connect(worker.control_store) as control:
                    assert control.execute("SELECT status FROM sqb_runs").fetchone() == (
                        test_case.expected_status,
                    )
                    assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (
                        0,
                    )
                    assert control.execute(
                        "SELECT count(*) FROM sqb_concurrency_slots"
                    ).fetchone() == (0,)
                    assert control.execute(
                        "SELECT count(*) FROM sqb_runs WHERE worker_instance IS NOT NULL"
                    ).fetchone() == (0,)
                    assert (
                        control.execute("SELECT request_json FROM sqb_runs").fetchone() == request
                    )
                    assert control.execute(
                        "SELECT count(*) FROM recall_events WHERE event_type='run_claimed'"
                    ).fetchone() == (1,)
                    assert control.execute(
                        "SELECT count(*) FROM recall_events WHERE event_type='run_terminated'"
                    ).fetchone() == (1,)
                    assert control.execute(
                        "SELECT json_extract(payload, '$.change.change.exit_code') FROM recall_events "
                        "WHERE event_type='run_terminated'"
                    ).fetchone() == (None,)
                assert not (worker.project / "warehouse.duckdb").exists()
        finally:
            with suppress(ProcessLookupError):
                signal.pidfd_send_signal(handle, signal.SIGKILL)
            os.close(handle)


@pytest.mark.skipif(sys.platform != "linux", reason="Linux inherited-lock and pidfd recovery")
@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            "a launched worker lost with its scheduler",
            "SELECT 23 AS amount",
            "",
            "failed",
            [],
            launcher="uncooperative",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_lost_with_its_scheduler_when_restarted_then_the_run_fails_naming_the_restart(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    edge_case: dict[str, Any] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/lost_worker_restart.json").read_text()
    )
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        pid: int = wait_for_interpreter(worker.process, worker.project / "worker.pid", worker.log)
        worker.process.kill()
        assert worker.process.wait(timeout=10) == -signal.SIGKILL
        os.kill(pid, signal.SIGKILL)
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
            wait_for_log(process, log, "Run process supervision recovered for run", timeout=45)
            run: dict[str, Any] = wait_for_run(worker.api, process, log)
            assert (run["status"], run["status_reason"]) == (
                test_case.expected_status,
                edge_case["expected_reason"],
            ), log.read_text()
            assert "Run process launched for run" not in log.read_text()


@pytest.mark.skipif(sys.platform != "linux", reason="Linux process signals")
@pytest.mark.parametrize(
    "test_case",
    [
        LostWorkerTestCase(
            description="a worker killed while it builds a node",
            fixture="benchmarks/duckshop/edge_cases/orchestration/worker_lost_mid_node.json",
            node_module="python/nodes/fulfil.py",
            node_source=_HELD_UNTIL_KILLED,
            files={},
            model_sql="SELECT 1 AS amount",
            job_select="orders fulfil",
            failed_node="asset:fulfil",
            expected_status="failed",
        ),
        LostWorkerTestCase(
            description="a worker killed while a loader no source declares runs",
            fixture="benchmarks/duckshop/edge_cases/orchestration/worker_lost_mid_loader.json",
            node_module="python/nodes/loads.py",
            node_source=_LOADER_HELD_UNTIL_KILLED,
            files={"sql/sources/raw.yml": _HELD_SOURCE},
            model_sql='SELECT CAST(order_id AS BIGINT) AS amount FROM __source("raw_held")',
            job_select="+orders",
            failed_node="source:stage_held",
            expected_status="failed",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_killed_mid_node_when_the_run_ends_then_that_node_names_the_lost_worker(
    test_case: LostWorkerTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    edge_case: dict[str, Any] = json.loads(Path(test_case.fixture).read_text())
    execution: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql=test_case.model_sql,
        warehouse_query="",
        expected_status=test_case.expected_status,
        expected_rows=[],
        files=node_module_files(
            test_case.node_module, test_case.node_source.format(directory=str(tmp_path))
        )
        | test_case.files,
        default_job_files={
            "orchestration/jobs/annual_orders_job.toml": (
                'name = "annual_orders_job"\n'
                'description = "Build orders, then fulfil them."\n'
                f'select = "{test_case.job_select}"\n'
            )
        },
    )
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        execution,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        pid: int = wait_for_interpreter(worker.process, tmp_path / "worker.pid", worker.log)
        running: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, pending=frozenset({"queued", "launched"})
        )
        heard_before: datetime = datetime.fromisoformat(
            wait_for_run(
                worker.api, worker.process, worker.log, pending=frozenset({"queued", "launched"})
            )["last_heartbeat_at"]
        )
        os.kill(pid, signal.SIGKILL)
        killed_at: datetime = datetime.now(UTC)
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        with sqlite3.connect(worker.control_store) as control:
            nodes: dict[str, list[str | None]] = {
                key: [status, code]
                for key, status, code in control.execute(
                    "SELECT node_key, status, error_code FROM sqb_run_nodes "
                    "WHERE run_id=? AND kind='node'",
                    (run["run_id"],),
                ).fetchall()
            }
        admin: dict[str, Any] = provision_person(
            worker.control_store.parent.parent, "create-user", "orders-admin"
        )
        session: tuple[str, str] = person_login(worker.api, admin["name"])
        with urlopen(
            Request(
                f"{worker.api.url}/api/control/locations/{worker.api.location_id}/targets/"
                f"development/runs/{run['run_id']}/nodes/{quote(test_case.failed_node, safe='')}/error",
                headers=person_headers(session),
            ),
            timeout=5,
        ) as response:
            failure: dict[str, Any] = json.load(response)

    assert running["status"] == "running"
    assert run["status"] == test_case.expected_status, worker.log.read_text()
    assert nodes == edge_case["expected_statuses"]
    assert failure["error_code"] == edge_case["expected_statuses"][test_case.failed_node][1]
    worker_id: UUID = uuid5(UUID(run["run_id"]), "run_claimed")
    message: re.Match[str] | None = re.match(
        edge_case["expected_message"].format(worker_id=worker_id), failure["message"]
    )
    assert message is not None, failure["message"]
    heard: datetime = datetime.strptime(message["heard"], "%Y-%m-%d %H:%M:%S").replace(tzinfo=UTC)
    assert heard_before.replace(microsecond=0) <= heard <= killed_at, (heard_before, failure)


@pytest.mark.skipif(sys.platform != "linux", reason="Linux process signals")
@pytest.mark.parametrize(
    "test_case",
    [
        LostRunTakeoverTestCase(
            description="a warehouse that confirms the lost run stopped lets the next run build",
            case="confirmed",
            answer=_CONFIRMED,
            expected_reason_names_lost_run=False,
        ),
        LostRunTakeoverTestCase(
            description="a warehouse that can't confirm it fails the node the lost run held",
            case="unconfirmed",
            answer=_UNCONFIRMED,
            expected_reason_names_lost_run=True,
        ),
        LostRunTakeoverTestCase(
            description="a run that loads the source without selecting it can't skip the check",
            case="unconfirmed_unselected_source",
            answer=_UNCONFIRMED,
            expected_reason_names_lost_run=True,
            next_job="orders_job",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_killed_mid_node_when_the_next_run_takes_the_node_then_it_stops_the_lost_run_first(
    test_case: LostRunTakeoverTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    expected: dict[str, Any] = json.loads(
        Path("benchmarks/duckshop/edge_cases/orchestration/lost_run_takeover.json").read_text()
    )["cases"][test_case.case]
    execution: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql='SELECT CAST(order_id AS BIGINT) AS amount FROM __source("raw_held")',
        warehouse_query="",
        expected_status="failed",
        expected_rows=[],
        files=node_module_files(
            "python/nodes/loads.py", _LOADER_HELD_ON_FIRST_LOAD.format(directory=str(tmp_path))
        )
        | node_module_files(
            "python/nodes/warehouse.py",
            _RECORDED_CANCEL.format(directory=str(tmp_path), answer=test_case.answer),
        )
        | {
            "sql/sources/raw.yml": _HELD_SOURCE,
            "orchestration/jobs/orders_job.toml": (
                'name = "orders_job"\n'
                'description = "Build orders from the raw orders it loads."\n'
                'select = "orders"\n'
            ),
        },
        default_job_files={
            "orchestration/jobs/annual_orders_job.toml": (
                'name = "annual_orders_job"\n'
                'description = "Load raw orders, then build orders."\n'
                'select = "+orders"\n'
            ),
        },
    )
    with scheduled_worker(tmp_path, monkeypatch, execution) as worker:
        pid: int = wait_for_interpreter(worker.process, tmp_path / "worker.pid", worker.log)
        os.kill(pid, signal.SIGKILL)
        lost: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        next_run: str = queue_job_run(worker.api.location_id, test_case.next_job)
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log, run_id=next_run)
        with sqlite3.connect(worker.control_store) as control:
            nodes: dict[str, list[str | None]] = {
                key: [status, code]
                for key, status, code in control.execute(
                    "SELECT node_key, status, error_code FROM sqb_run_nodes "
                    "WHERE run_id=? AND kind='node'",
                    (next_run,),
                ).fetchall()
            }

    assert lost["status"] == "failed", worker.log.read_text()
    assert run["status"] == expected["expected_status"], worker.log.read_text()
    assert nodes == expected["expected_statuses"]
    assert (tmp_path / "cancelled").read_text().split() == [lost["run_id"]]
    assert (lost["run_id"] in str(run["status_reason"])) == (
        test_case.expected_reason_names_lost_run
    ), run
