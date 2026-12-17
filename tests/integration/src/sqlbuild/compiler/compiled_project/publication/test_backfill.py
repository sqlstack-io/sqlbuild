"""Explicit backfills and their reruns execute the same pinned window through real workers."""

import json
import sqlite3
import subprocess
import sys
from dataclasses import replace
from pathlib import Path
from typing import Any
from uuid import uuid4

import duckdb
import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    BackfillExecutionTestCase,
    GroupBackfillWindowTestCase,
    GroupLaunch,
    WindowedBuildTestCase,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    cursorless_group_case,
    group_request,
    run_sqb,
    scheduled_worker,
    wait_for_run,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files


@pytest.mark.parametrize(
    "test_case",
    [
        BackfillExecutionTestCase(
            description="local integer window overrides authored bounds and survives group rerun",
            model_sql="SELECT 1 AS amount",
            warehouse_query="SELECT amount FROM orders ORDER BY amount",
            expected_status="success",
            expected_rows=[(23,), (37,)],
            files={
                "sql/models/orders.sql": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/backfill_integer.sql"
                ).read_text()
            },
            window_arguments=("--start-cursor-int", "3", "--end-cursor-int", "6"),
            expected_window={"kind": "integer", "start": 3, "end": 6},
        ),
        BackfillExecutionTestCase(
            description="Docker timestamp window normalizes offsets and survives group rerun",
            model_sql="SELECT 1 AS amount",
            warehouse_query="SELECT amount FROM orders ORDER BY amount",
            expected_status="success",
            expected_rows=[(23,), (37,)],
            launcher="docker",
            files={
                "sql/models/orders.sql": Path(
                    "benchmarks/duckshop/edge_cases/orchestration/backfill_timestamp.sql"
                ).read_text()
            },
            window_arguments=(
                "--start-cursor-ts",
                "2026-07-03T05:30:00+05:30",
                "--end-cursor-ts",
                "2026-07-05T05:30:00+05:30",
            ),
            expected_window={
                "kind": "timestamp",
                "start": "2026-07-03T00:00:00Z",
                "end": "2026-07-05T00:00:00Z",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_explicit_backfill_bounds_when_running_and_rerunning_a_group_then_only_its_frozen_window_is_written(
    test_case: BackfillExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    test_case = replace(
        test_case,
        files=test_case.files
        | {
            "sql/sources/raw_orders.yml": "sources:\n  - name: raw_orders\n    description: Synthetic order windows.\n    schema: main\n    table: raw_orders\n",
            "orchestration/jobs/windowed_orders_job.toml": (
                'name = "windowed_orders_job"\n'
                'description = "Windowed orders."\n'
                'select = "orders"\n'
                "\n"
                "[settings]\n"
                'start_cursor = "0"\n'
                'end_cursor = "1"\n'
            ),
            # A member whose selection holds no cursor node still runs in the group's window.
            "sql/models/order_counts.sql": Path(
                "benchmarks/duckshop/edge_cases/orchestration/backfill_plain_member.sql"
            ).read_text(),
            "orchestration/jobs/order_counts_job.toml": (
                'name = "order_counts_job"\n'
                'description = "Count orders."\n'
                'select = "order_counts"\n'
            ),
            "orchestration/job_groups/annual_orders_job_group.toml": (
                'name = "annual_orders_job_group"\n'
                'description = "Windowed group."\n'
                'jobs = ["windowed_orders_job", "order_counts_job"]\n'
            ),
        },
        default_job_files={},
    )
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        with duckdb.connect(str(worker.project / "warehouse.duckdb")) as warehouse:
            warehouse.execute(
                "CREATE TABLE raw_orders AS SELECT * FROM (VALUES (11, 2, TIMESTAMP '2026-07-02'), (23, 3, TIMESTAMP '2026-07-03'), (37, 6, TIMESTAMP '2026-07-04'), (41, 7, TIMESTAMP '2026-07-05')) t(amount, batch_id, ordered_at)"
            )
        executable: str = str(Path(sys.executable).with_name("sqb"))
        run_id: str = str(uuid4())
        arguments: list[str] = [
            executable,
            "admin",
            "--database-env",
            "SQLBUILD_SCHEDULER_TEST_STORE",
            "request-run",
            worker.api.location_id,
            "annual_orders_job_group",
            "--target",
            "development",
            "--run-id",
            run_id,
            "--reason",
            "Backfill an explicit order window",
            "--json",
            *test_case.window_arguments,
        ]
        rejected: subprocess.CompletedProcess[str] = subprocess.run(
            arguments[:-2], capture_output=True, text=True, timeout=10, check=False
        )
        assert rejected.returncode != 0
        assert "both start and end of exactly one cursor type" in rejected.stderr
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute("SELECT count(*) FROM sqb_runs").fetchone() == (0,)
        for expected in [True, False]:
            requested: subprocess.CompletedProcess[str] = subprocess.run(
                arguments, capture_output=True, text=True, timeout=10, check=False
            )
            assert requested.returncode == 0, requested.stderr
            assert json.loads(requested.stdout) == {"run_id": run_id, "applied": expected}
        completed: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, run_id=run_id
        )
        assert completed["status"] == test_case.expected_status, worker.log.read_text()
        with duckdb.connect(str(worker.project / "warehouse.duckdb")) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows
            warehouse.execute("UPDATE raw_orders SET amount=amount+100")
        retry_id: str = str(uuid4())
        retried: subprocess.CompletedProcess[str] = subprocess.run(
            [
                executable,
                "admin",
                "--database-env",
                "SQLBUILD_SCHEDULER_TEST_STORE",
                "rerun-run",
                run_id,
                "--run-id",
                retry_id,
                "--reason",
                "Repeat the same explicit order window",
            ],
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        assert retried.returncode == 0, retried.stderr
        assert not retried.stdout
        assert retried.stderr.endswith(f"Queued a rerun of run {run_id} ({retry_id})\n")
        retry: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, run_id=retry_id
        )
        assert retry["status"] == test_case.expected_status, worker.log.read_text()
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == [(123,), (137,)]
            assert warehouse.sql("SELECT order_count FROM order_counts").fetchall() == [(4,)]
        with sqlite3.connect(worker.control_store) as control:
            requests: list[dict[str, Any]] = [
                json.loads(row[0])
                for row in control.execute("SELECT request_json FROM sqb_runs").fetchall()
            ]
            assert len(requests) == 6
            assert all(request["window"] == test_case.expected_window for request in requests)
            assert {request["origin"] for request in requests} == {"backfill", "rerun"}
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)
            assert control.execute(
                "SELECT count(*) FROM sqb_security_audit WHERE action='job.run_requested'"
            ).fetchone() == (1,)


@pytest.mark.parametrize(
    "test_case",
    [
        GroupBackfillWindowTestCase(
            description="a group whose members load and build nothing with a cursor is refused, "
            "and runs without the window",
            group="orders_job_group",
            launches=[
                GroupLaunch(
                    description="the backfill is refused before any run is recorded",
                    window=("--start-cursor-int", "2", "--end-cursor-int", "4"),
                    expected_refused=True,
                    expected_stderr="no node job group orders_job_group selects uses a cursor",
                    expected_runs=0,
                ),
                GroupLaunch(
                    description="the group runs without a window",
                    window=(),
                    expected_refused=False,
                    expected_stderr="",
                    expected_runs=3,
                ),
            ],
            table_query="SELECT order_count FROM order_counts",
            expected_rows=[(3,)],
        ),
        GroupBackfillWindowTestCase(
            description="a group with a loader that has cursor_column runs every member in the "
            "window, which includes payment 4",
            group="payments_job_group",
            launches=[
                GroupLaunch(
                    description="the backfill applies",
                    window=("--start-cursor-int", "2", "--end-cursor-int", "4"),
                    expected_refused=False,
                    expected_stderr="",
                    expected_runs=3,
                )
            ],
            table_query="SELECT payment_total FROM payment_totals",
            expected_rows=[(2 + 3 + 4,)],
        ),
        GroupBackfillWindowTestCase(
            description="a group whose loader no source declares runs in the window, as its "
            "cursor column may take it",
            group="refunds_job_group",
            launches=[
                GroupLaunch(
                    description="the backfill applies",
                    window=("--start-cursor-int", "2", "--end-cursor-int", "4"),
                    expected_refused=False,
                    expected_stderr="",
                    expected_runs=2,
                )
            ],
            table_query="SELECT sum(refund_seq) FROM __loader__staged_refunds",
            expected_rows=[(2 + 3 + 4,)],
        ),
        GroupBackfillWindowTestCase(
            description="a group of only a Python asset runs in the window, which the asset may read",
            group="refund_window_job_group",
            launches=[
                GroupLaunch(
                    description="the backfill applies",
                    window=("--start-cursor-int", "2", "--end-cursor-int", "4"),
                    expected_refused=False,
                    expected_stderr="",
                    expected_runs=2,
                )
            ],
            table_query="SELECT 1",
            expected_rows=[(1,)],
            expected_windows="2|5\n",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_backfill_when_requested_then_only_a_group_with_a_cursor_node_takes_the_window(
    test_case: GroupBackfillWindowTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    windows: Path = tmp_path / "windows.txt"
    windows.write_text("")
    monkeypatch.setenv("WINDOWS_FILE", str(windows))
    worker_case: WorkerExecutionTestCase = cursorless_group_case(test_case.description)
    with scheduled_worker(tmp_path, monkeypatch, worker_case) as worker:
        run_id: str = str(uuid4())
        request: list[str] = group_request(worker.api.location_id, test_case.group, run_id)
        for launch in test_case.launches:
            requested: subprocess.CompletedProcess[str] = subprocess.run(
                [*request, *launch.window], capture_output=True, text=True, timeout=10, check=False
            )
            assert (requested.returncode != 0) == launch.expected_refused, (
                f"{launch.description}: {requested.stderr}"
            )
            assert launch.expected_stderr in requested.stderr
            with sqlite3.connect(worker.control_store) as control:
                assert control.execute("SELECT count(*) FROM sqb_runs").fetchone() == (
                    launch.expected_runs,
                )
        completed: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, run_id=run_id
        )
        assert completed["status"] == "success", worker.log.read_text()
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.table_query).fetchall() == test_case.expected_rows
    assert windows.read_text() == test_case.expected_windows


@pytest.mark.parametrize(
    "test_case",
    [
        WindowedBuildTestCase(
            description="a Python asset beside a model without a cursor takes the window",
            select=("refund_window", "order_flags"),
            expected_return_code=0,
            expected_output="",
            expected_windows="2|5\n",
        ),
        WindowedBuildTestCase(
            description="an asset declared for another target doesn't take the window",
            select=("refund_archive", "order_flags"),
            expected_return_code=1,
            expected_output="no selected node uses a cursor, so the window would be ignored",
            expected_windows="",
        ),
        WindowedBuildTestCase(
            description="a build of only a model without a cursor refuses the window",
            select=("order_flags",),
            expected_return_code=1,
            expected_output="no selected node uses a cursor, so the window would be ignored",
            expected_windows="",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_windowed_build_with_a_python_asset_when_planned_then_the_asset_takes_the_window(
    test_case: WindowedBuildTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    windows: Path = tmp_path / "windows.txt"
    windows.write_text("")
    monkeypatch.setenv("WINDOWS_FILE", str(windows))
    project: Path = tmp_path / "project"
    write_files(
        project_dir=project,
        files=cursorless_group_case(test_case.description).files
        | {
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\n'
                '[connections.local]\ndatabase = "warehouse.duckdb"\n'
                '[targets.development]\nschema = "main"\n'
                '[targets.production]\nschema = "production"\n'
            ),
            "python/nodes/assets/refund_archive/asset.py": (
                "from sqlbuild.assets import asset\n\n\n"
                '@asset(targets=["production"])\n'
                "def refund_archive(ctx):\n"
                '    """Archive refunds, on production only."""\n'
                '    raise AssertionError("refund_archive ran on a target it is not declared for")\n'
            ),
            "sql/models/order_flags.sql": (
                "MODEL (description 'Order flags.', materialized table);\nSELECT 1 AS flag\n"
            ),
        },
    )

    built: subprocess.CompletedProcess[str] = run_sqb(
        project,
        "--no-color",
        "build",
        "--target",
        "development",
        "--select",
        *test_case.select,
        "--start-cursor-int",
        "2",
        "--end-cursor-int",
        "4",
    )

    assert built.returncode == test_case.expected_return_code, built.stdout + built.stderr
    assert test_case.expected_output in built.stdout + built.stderr
    assert windows.read_text() == test_case.expected_windows
