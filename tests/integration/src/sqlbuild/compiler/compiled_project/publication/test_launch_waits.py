"""The launch waits publication tests share hold on a slow hosted runner."""

import subprocess
import sys
from pathlib import Path

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    HeldWarehouseTestCase,
    LatePidTestCase,
    ScheduledWorker,
    SlowServerStartTestCase,
    SnapshotApi,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    api_address,
    duckdb_rows,
    uncooperative_worker_pid,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SlowServerStartTestCase(
            description="a server ready after 12 s, as a session's first starts have been",
            ready_after_seconds=12.0,
            address="127.0.0.1:4242",
            expected_api_url="http://127.0.0.1:4242",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_slow_server_start_when_waiting_for_its_api_then_returns_its_address(
    tmp_path: Path, test_case: SlowServerStartTestCase
) -> None:
    log: Path = tmp_path / "server.log"
    log.write_text("Starting platform maintenance...\n")
    process: subprocess.Popen[bytes] = subprocess.Popen(
        [
            sys.executable,
            "-c",
            "import sys, time\n"
            f"time.sleep({test_case.ready_after_seconds})\n"
            f"open(sys.argv[1], 'a').write('Control API ready: {test_case.address}\\n')\n"
            "time.sleep(60)\n",
            str(log),
        ]
    )
    try:
        address: str = api_address(process, log)
    finally:
        process.kill()
        _ = process.wait()

    assert address == test_case.expected_api_url


@pytest.mark.parametrize(
    "test_case",
    [
        HeldWarehouseTestCase(
            description="the location's process still holds the warehouse after its run",
            held_seconds=2.0,
            expected_rows=[(5,)],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_warehouse_another_process_holds_when_reading_it_then_waits_for_release(
    tmp_path: Path, test_case: HeldWarehouseTestCase
) -> None:
    warehouse: Path = tmp_path / "warehouse.duckdb"
    holder: subprocess.Popen[str] = subprocess.Popen(
        [
            sys.executable,
            "-c",
            "import sys, time, duckdb\n"
            "connection = duckdb.connect(sys.argv[1])\n"
            "connection.execute('CREATE TABLE orders AS SELECT 5 AS amount')\n"
            "print('held', flush=True)\n"
            f"time.sleep({test_case.held_seconds})\n",
            str(warehouse),
        ],
        stdout=subprocess.PIPE,
        text=True,
    )
    try:
        assert holder.stdout is not None
        assert holder.stdout.readline() == "held\n"
        rows: list[tuple[object, ...]] = duckdb_rows(warehouse, "SELECT amount FROM orders")
    finally:
        holder.kill()
        _ = holder.wait()

    assert rows == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        LatePidTestCase(
            description="the PID file exists empty before the worker writes its PID",
            pid_after_seconds=0.5,
            expected_reads_worker_pid=True,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_empty_pid_file_when_reading_the_worker_pid_then_waits_for_the_pid(
    tmp_path: Path, test_case: LatePidTestCase
) -> None:
    log: Path = tmp_path / "scheduler.log"
    log.write_text("")
    process: subprocess.Popen[bytes] = subprocess.Popen(
        [
            sys.executable,
            "-c",
            "import os, sys, time\n"
            "from pathlib import Path\n"
            "pidfile = Path(sys.argv[1]) / 'worker.pid'\n"
            "pidfile.touch()\n"
            "print('created', flush=True)\n"
            f"time.sleep({test_case.pid_after_seconds})\n"
            "pidfile.write_text(str(os.getpid()))\n"
            "time.sleep(60)\n",
            str(tmp_path),
        ],
        stdout=subprocess.PIPE,
    )
    worker: ScheduledWorker = ScheduledWorker(
        api=SnapshotApi(url="http://127.0.0.1:9", location_id="orders", bearer="unused"),
        project=tmp_path,
        control_store=tmp_path / "control.sqlite",
        process=process,
        log=log,
    )
    try:
        assert process.stdout is not None
        assert process.stdout.readline() == b"created\n"
        pid: int = uncooperative_worker_pid(worker)
    finally:
        process.kill()
        _ = process.wait()

    assert (pid == process.pid) is test_case.expected_reads_worker_pid
