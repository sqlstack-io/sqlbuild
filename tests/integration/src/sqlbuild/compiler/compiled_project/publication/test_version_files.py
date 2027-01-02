"""A group member that starts on an older version than the location's current one builds that version's files."""

import json
import os
import shutil
import sqlite3
import subprocess
import sys
import time
from dataclasses import replace
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any
from urllib.request import Request, urlopen

import duckdb
import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    PinnedVersionFilesTestCase,
    PrunedVersionCopyTestCase,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    bearer_headers,
    current_snapshot,
    location_process,
    publish_generation,
    scheduled_worker,
    wait_for_run,
)
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

_EDGE_CASE: Path = Path("benchmarks/duckshop/edge_cases/orchestration/pinned_version_files.json")
_OUTPUTS_CASE: Path = Path(
    "benchmarks/duckshop/edge_cases/orchestration/pinned_version_outputs.json"
)
_HOLD: str = '''\
import time
from pathlib import Path

from sqlbuild.assets import AssetContext, asset

DIRECTORY = Path({directory!r})


@asset
def hold(ctx: AssetContext) -> None:
    """Hold staging until the test has published the next version."""
    (DIRECTORY / "hold.started").write_text("started")
    while not (DIRECTORY / "hold.release").exists():
        time.sleep(0.05)
'''


@pytest.mark.parametrize(
    "test_case",
    [
        PinnedVersionFilesTestCase(
            description="a pinned member starts from its version's file copy after a newer version publishes and builds into the project's database, which no copy holds",
            keep_copy=True,
            expected_marts_status="success",
            expected_reason="",
            warehouse_query="SELECT amount FROM totals",
            expected_rows=[(11,)],
            database_file="warehouse.db",
        ),
        PinnedVersionFilesTestCase(
            description="without its version's file copy the member refuses the changed project",
            keep_copy=False,
            expected_marts_status="failed",
            expected_reason="run process node content differs from the pinned snapshot: model:totals",
            warehouse_query="SELECT count(*) FROM duckdb_tables() WHERE table_name='totals'",
            expected_rows=[(0,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_pinned_group_when_a_newer_version_publishes_mid_run_then_later_members_build_the_pinned_files(
    test_case: PinnedVersionFilesTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    edge_case: dict[str, Any] = json.loads(_EDGE_CASE.read_text())
    execution: WorkerExecutionTestCase = replace(
        WorkerExecutionTestCase(
            description=test_case.description,
            model_sql="SELECT 1 AS amount",
            warehouse_query="",
            expected_status=test_case.expected_marts_status,
            expected_rows=[],
        ),
        files=edge_case["files"]
        | node_module_files("python/nodes/staging.py", _HOLD.format(directory=str(tmp_path)))
        | {
            "sqlbuild_project.toml": 'name = "orders"\nadapter = "duckdb"\n'
            f'[connections.local]\ndatabase = "{test_case.database_file}"\n'
            '[targets.development]\nschema = "main"\n'
        },
        default_job_files={},
        queued=("nightly_job_group",),
        warehouse_setup=lambda path: duckdb.connect(
            str(path.with_name(test_case.database_file))
        ).close(),
    )
    with scheduled_worker(tmp_path, monkeypatch, execution) as worker:
        deadline: float = time.monotonic() + 60
        while not (tmp_path / "hold.started").exists():
            assert worker.process.poll() is None, worker.log.read_text()
            assert time.monotonic() < deadline, worker.log.read_text()
            time.sleep(0.05)
        copies: Path = worker.project / ".sqlbuild/snapshots" / worker.api.location_id
        version_one: str = current_snapshot(worker.api, "development")["record"]["snapshot_id"]
        assert (copies / version_one).is_dir(), (
            f"{test_case.description}: publishing version 1 keeps its copy"
        )
        {True: lambda: None, False: lambda: shutil.rmtree(copies)}[test_case.keep_copy]()
        for relative, text in edge_case["version_two"].items():
            _ = (worker.project / relative).write_text(text)
        published: subprocess.CompletedProcess[str] = subprocess.run(
            [str(Path(sys.executable).with_name("sqb")), "location", "publish"]
            + ["--project-dir", str(worker.project), "--location-id", worker.api.location_id]
            + ["--target", "development", "--server", worker.api.url, "--generation", "2"],
            env=os.environ | {"SQLBUILD_LOCATION_TOKEN": worker.api.bearer},
            capture_output=True,
            text=True,
            timeout=60,
            check=False,
        )
        assert published.returncode == 0, published.stderr
        _ = (tmp_path / "hold.release").write_text("release")
        group: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="nightly_job_group"
        )
        request: Request = Request(
            f"{worker.api.url}/api/locations/{worker.api.location_id}/targets/development/runs",
            headers={**bearer_headers(worker.api.bearer)},
        )
        with urlopen(request, timeout=5) as response:
            runs: dict[str, Any] = {run["job_key"]: run for run in json.load(response)["runs"]}
        log: str = worker.log.read_text()
        assert runs["staging_job"]["status"] == "success", log
        assert runs["marts_job"]["status"] == test_case.expected_marts_status, log
        assert runs["marts_job"]["snapshot_generation"] == 1, (
            f"{test_case.description}: the pinned member starts on the group's version"
        )
        assert test_case.expected_reason in log, log
        assert ("differs from the pinned snapshot" in log) != test_case.keep_copy, log
        assert group["status"] == {"success": "success"}.get(
            test_case.expected_marts_status, "failed"
        ), log
    with duckdb.connect(str(worker.project / test_case.database_file), read_only=True) as warehouse:
        rows: list[tuple[int, ...]] = warehouse.execute(test_case.warehouse_query).fetchall()
    assert rows == test_case.expected_rows, test_case.description
    assert not list(copies.glob(f"*/{test_case.database_file}*")), (
        f"{test_case.description}: no copy holds the location's database or its WAL"
    )


@pytest.mark.parametrize(
    "test_case",
    [
        PrunedVersionCopyTestCase(
            description="version 1's copy, past the seven days kept, holds a file the asset wrote",
            aged_days=8,
            expected_result="written under the working directory",
            expected_beside="written beside the asset",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_pinned_member_wrote_into_its_version_copy_when_the_aged_copies_are_pruned_then_its_files_survive(
    test_case: PrunedVersionCopyTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    edge_case: dict[str, Any] = json.loads(_EDGE_CASE.read_text())
    outputs: dict[str, Any] = json.loads(_OUTPUTS_CASE.read_text())
    execution: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 1 AS amount",
        warehouse_query="",
        expected_status="success",
        expected_rows=[],
        files=edge_case["files"]
        | outputs["files"]
        | node_module_files("python/nodes/staging.py", _HOLD.format(directory=str(tmp_path)))
        | {
            "sqlbuild_project.toml": 'name = "orders"\nadapter = "duckdb"\n'
            '[connections.local]\ndatabase = "warehouse.db"\n'
            '[targets.development]\nschema = "main"\n'
        },
        default_job_files={},
        queued=("nightly_job_group",),
        warehouse_setup=lambda path: duckdb.connect(str(path.with_name("warehouse.db"))).close(),
    )
    with scheduled_worker(tmp_path, monkeypatch, execution) as worker:
        deadline: float = time.monotonic() + 60
        while not (tmp_path / "hold.started").exists():
            assert worker.process.poll() is None, worker.log.read_text()
            assert time.monotonic() < deadline, worker.log.read_text()
            time.sleep(0.05)
        for relative, text in edge_case["version_two"].items():
            _ = (worker.project / relative).write_text(text)
        published: subprocess.CompletedProcess[str] = publish_generation(
            worker.project, worker.api, 2
        )
        assert published.returncode == 0, published.stderr
        _ = (tmp_path / "hold.release").write_text("release")
        group: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="nightly_job_group"
        )
        assert group["status"] == "success", worker.log.read_text()
        # Version 3 leaves version 2, whose copy no asset wrote into, no longer current either.
        for relative, text in outputs["version_three"].items():
            _ = (worker.project / relative).write_text(text)
        published = publish_generation(worker.project, worker.api, 3)
        assert published.returncode == 0, published.stderr
    with sqlite3.connect(worker.control_store) as control:
        versions: dict[int, str] = dict(
            control.execute("SELECT generation, snapshot_id FROM sqb_snapshots").fetchall()
        )
    copies: Path = worker.project / ".sqlbuild/snapshots" / worker.api.location_id
    beside: Path = copies / versions[1] / "python/nodes/write_output/beside.txt"
    # Copies hard-link their files' content; version 2's totals is in no other version.
    blobs: dict[int, Path] = {
        blob.stat().st_ino: blob for blob in (copies.parent / "blobs").iterdir()
    }
    only_version_two: Path = blobs[(copies / versions[2] / "sql/models/totals.sql").stat().st_ino]
    assert beside.read_text() == test_case.expected_beside, (
        f"{test_case.description}: the marts member ran from version 1's copy"
    )
    aged: str = (datetime.now(UTC) - timedelta(days=test_case.aged_days)).strftime(
        "%Y-%m-%dT%H:%M:%S.%fZ"
    )
    with sqlite3.connect(worker.control_store) as control:
        _ = control.execute(
            "UPDATE sqb_snapshots SET published_at = ? "
            "WHERE snapshot_id NOT IN (SELECT snapshot_id FROM sqb_current_snapshots)",
            (aged,),
        )
        _ = control.execute("UPDATE sqb_runs SET ended_at = ?", (aged,))
        _ = control.execute("DELETE FROM sqb_scheduler_lease")

    log: Path = tmp_path / "restarted.log"
    with location_process(
        [str(Path(sys.executable).with_name("sqb")), "scheduler"]
        + ["--database-env", "SQLBUILD_SCHEDULER_TEST_STORE"]
        + ["--config", str(tmp_path / "server.toml")],
        log,
        tmp_path / "restarted.stdout",
    ) as restarted:
        deadline = time.monotonic() + 60
        # The prune removes content no copy uses only after it has decided every copy, so once
        # version 2's copy and its content are gone, version 1's copy has been decided too.
        while (copies / versions[2]).exists() or only_version_two.exists():
            assert restarted.poll() is None, log.read_text()
            assert time.monotonic() < deadline, f"The aged copy was not pruned: {log.read_text()}"
            time.sleep(0.1)

    assert (worker.project / "outputs/result.txt").read_text() == test_case.expected_result
    assert beside.exists(), f"{test_case.description}: the prune deleted the asset's file"
    assert beside.read_text() == test_case.expected_beside
