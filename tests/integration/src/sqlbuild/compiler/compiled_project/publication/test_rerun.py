"""Pinned retries rebuild failed and skipped nodes without repeating successful writes, and a job's retry starts while its run goes on."""

import json
import sqlite3
import subprocess
import sys
from dataclasses import replace
from datetime import datetime
from pathlib import Path
from typing import Any
from uuid import uuid4

import duckdb
import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    FunctionRerunTestCase,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    control_query,
    scheduled_worker,
    selected_nodes,
    started_and_frozen_functions,
    wait_for_run,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_login,
    person_request,
    provision_person,
)


_EXCLUDED_FUNCTIONS_RERUN: Path = Path(
    "benchmarks/duckshop/edge_cases/orchestration/excluded_functions_rerun"
)


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            description="local group retries only failed and skipped nodes",
            model_sql="SELECT 11 AS amount",
            warehouse_query="SELECT amount FROM orders UNION ALL SELECT amount FROM totals ORDER BY amount",
            expected_status="success",
            expected_rows=[(17,), (99,)],
        ),
        WorkerExecutionTestCase(
            description="Docker group retries only failed and skipped nodes",
            model_sql="SELECT 11 AS amount",
            warehouse_query="SELECT amount FROM orders UNION ALL SELECT amount FROM totals ORDER BY amount",
            expected_status="success",
            expected_rows=[(17,), (99,)],
            launcher="docker",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failed_group_when_retrying_from_failure_then_successful_nodes_are_not_rewritten(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    test_case = replace(
        test_case,
        files={
            "sql/models/broken_orders.sql": Path(
                "benchmarks/duckshop/edge_cases/orchestration/rerun_from_failure.sql"
            ).read_text(),
            "sql/models/totals.sql": (
                "MODEL (description 'Downstream totals.', materialized table);\n"
                'SELECT amount FROM __ref("broken_orders")\n'
            ),
            "sql/models/inventory.sql": (
                "MODEL (description 'Independent inventory.', materialized table);\n"
                "SELECT 29 AS amount\n"
            ),
            "orchestration/jobs/staging_job.toml": (
                'name = "staging_job"\n'
                'description = "Stage orders."\n'
                'select = "orders broken_orders"\n'
            ),
            "orchestration/jobs/marts_job.toml": (
                'name = "marts_job"\ndescription = "Build totals."\nselect = "totals"\n'
            ),
            "orchestration/jobs/stock_job.toml": (
                'name = "stock_job"\ndescription = "Build inventory."\nselect = "inventory"\n'
            ),
            "orchestration/job_groups/annual_orders_job_group.toml": (
                'name = "annual_orders_job_group"\n'
                'description = "Retry boundaries."\n'
                'jobs = ["stock_job", "marts_job", "staging_job"]\n'
            ),
        },
        default_job_files={},
        queued=("annual_orders_job_group",),
    )
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        source: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job_group"
        )
        assert source["status"] == "failed", worker.log.read_text()
        with duckdb.connect(str(worker.project / "warehouse.duckdb")) as warehouse:
            warehouse.execute("CREATE TABLE retry_ready AS SELECT 1 AS id")
            warehouse.execute("UPDATE orders SET amount=99")
            warehouse.execute("UPDATE inventory SET amount=71")
        run_id: str = str(uuid4())
        command: list[str] = [
            str(Path(sys.executable).with_name("sqb")),
            "admin",
            "--database-env",
            "SQLBUILD_SCHEDULER_TEST_STORE",
            "rerun-run",
            source["run_id"],
            "--run-id",
            run_id,
            "--from-failure",
            "--reason",
            "Retry failed and skipped nodes after fixing warehouse input.",
            "--json",
        ]
        for expected_applied in [True, False]:
            requested: subprocess.CompletedProcess[str] = subprocess.run(
                command, capture_output=True, text=True, timeout=10, check=False
            )
            assert requested.returncode == 0, requested.stderr
            assert json.loads(requested.stdout) == {"run_id": run_id, "applied": expected_applied}
        completed: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, run_id=run_id
        )
        assert completed["status"] == test_case.expected_status, worker.log.read_text()
        assert completed["snapshot_id"] == source["snapshot_id"]
        assert selected_nodes(worker.api, completed) == ["model:broken_orders", "model:totals"]
        assert completed["node_counts_json"] == {"success": 2}
        with sqlite3.connect(worker.control_store) as control:
            children: list[tuple[str, str]] = control.execute(
                "SELECT job_key, selection_json FROM sqb_runs WHERE parent_run_id=? ORDER BY job_key",
                (run_id,),
            ).fetchall()
            assert [(name, json.loads(selection)) for name, selection in children] == [
                ("marts_job", ["model:totals"]),
                ("staging_job", ["model:broken_orders"]),
            ]
            assert control.execute(
                "SELECT count(*) FROM sqb_security_audit WHERE action='run.rerun_requested'"
            ).fetchone() == (1,)
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows
            assert warehouse.sql("SELECT amount FROM inventory").fetchall() == [(71,)]


@pytest.mark.parametrize(
    "test_case",
    [
        FunctionRerunTestCase(
            description="a job that excludes its functions leaves them to the warehouse, as does its rerun",
            exclude='exclude = "kind:function"\n',
            expected_selections=(["model:broken_orders", "model:orders"], ["model:broken_orders"]),
            expected_functions=[],
        ),
        FunctionRerunTestCase(
            description="a job that excludes nothing creates the functions its models call, as does its rerun",
            exclude="",
            expected_selections=(
                ["model:broken_orders", "model:orders", "udf:order_double"],
                ["model:broken_orders", "udf:order_double"],
            ),
            expected_functions=["udf:order_double"],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_job_whose_model_calls_a_function_when_it_runs_and_reruns_from_failure_then_each_run_creates_exactly_the_functions_it_froze(
    test_case: FunctionRerunTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    edge_cases: Path = Path("benchmarks/duckshop/edge_cases/orchestration/excluded_functions_rerun")
    worker_case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 11 AS amount",
        warehouse_query="SELECT amount FROM broken_orders",
        expected_status="success",
        expected_rows=[(34,)],
        files={
            "sql/models/broken_orders.sql": (edge_cases / "broken_orders.sql").read_text(),
            "sql/functions/sql/order_double.sql": (edge_cases / "order_double.sql").read_text(),
            "orchestration/jobs/staging_job.toml": (edge_cases / "staging_job.toml")
            .read_text()
            .replace('exclude = "kind:function"\n', test_case.exclude),
        },
        default_job_files={},
        queued=("staging_job",),
        # The function another job created, which an excluding job calls.
        warehouse_setup=lambda database: (
            duckdb.connect(str(database))
            .execute("CREATE MACRO main.order_double(amount) AS amount * 2")
            .close()
        ),
    )
    with scheduled_worker(tmp_path, monkeypatch, worker_case) as worker:
        source: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="staging_job"
        )
        # It fails only at its cast, not as a run that would write what it did not freeze.
        assert (source["status"], source["status_reason"]) == (
            "failed",
            "model:broken_orders failed in staging (R002)",
        ), worker.log.read_text()
        with duckdb.connect(str(worker.project / "warehouse.duckdb")) as warehouse:
            warehouse.execute("CREATE TABLE retry_ready AS SELECT 1 AS id")
        run_id: str = str(uuid4())
        requested: subprocess.CompletedProcess[str] = subprocess.run(
            [
                str(Path(sys.executable).with_name("sqb")),
                "admin",
                "--database-env",
                "SQLBUILD_SCHEDULER_TEST_STORE",
                "rerun-run",
                source["run_id"],
                "--run-id",
                run_id,
                "--from-failure",
                "--reason",
                "Rerun the failed orders after fixing warehouse input.",
                "--json",
            ],
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        assert requested.returncode == 0, requested.stderr
        rerun: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log, run_id=run_id)
        assert rerun["status"] == "success", worker.log.read_text()
        assert (selected_nodes(worker.api, source), selected_nodes(worker.api, rerun)) == (
            test_case.expected_selections
        )
        database: str = f"sqlite://{worker.control_store}"
        assert started_and_frozen_functions(database, rerun["run_id"]) == (
            test_case.expected_functions,
            test_case.expected_functions,
        ), worker.log.read_text()
        assert started_and_frozen_functions(database, source["run_id"]) == (
            test_case.expected_functions,
            test_case.expected_functions,
        ), worker.log.read_text()
    with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
        assert warehouse.sql(worker_case.warehouse_query).fetchall() == worker_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            description="a named model's rerun on a group run",
            model_sql="SELECT 11 AS amount",
            warehouse_query="SELECT amount FROM broken_orders",
            expected_status="success",
            expected_rows=[(34,)],
            files={
                "sql/models/broken_orders.sql": (
                    _EXCLUDED_FUNCTIONS_RERUN / "broken_orders.sql"
                ).read_text(),
                "sql/functions/sql/order_double.sql": (
                    _EXCLUDED_FUNCTIONS_RERUN / "order_double.sql"
                ).read_text(),
                "orchestration/jobs/staging_job.toml": (
                    _EXCLUDED_FUNCTIONS_RERUN / "staging_job.toml"
                )
                .read_text()
                .replace('exclude = "kind:function"\n', ""),
                "orchestration/job_groups/annual_orders_job_group.toml": (
                    'name = "annual_orders_job_group"\n'
                    'description = "Stage orders."\n'
                    'jobs = ["staging_job"]\n'
                ),
            },
            default_job_files={},
            queued=("annual_orders_job_group",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_failed_group_when_a_person_reruns_a_named_model_then_its_member_rebuilds_the_function_the_model_calls(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        test_case,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        source: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job_group"
        )
        assert source["status"] == "failed", worker.log.read_text()
        with duckdb.connect(str(worker.project / "warehouse.duckdb")) as warehouse:
            warehouse.execute("CREATE TABLE retry_ready AS SELECT 1 AS id")
        admin: dict[str, Any] = provision_person(
            tmp_path / "control", "create-user", "orders-admin"
        )
        run_id: str = str(uuid4())
        assert person_request(
            worker.api,
            "/api/control/runs/rerun",
            body={
                "run_id": run_id,
                "source_run_id": source["run_id"],
                "from_failure": False,
                "reason": "Rerun the orders after fixing warehouse input.",
                "priority": 0,
                "nodes": ["model:broken_orders"],
            },
            session=person_login(worker.api, admin["name"]),
        ) == {"applied": True}
        rerun: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log, run_id=run_id)
        assert rerun["status"] == "success", worker.log.read_text()
        database: str = f"sqlite://{worker.control_store}"
        ((child,),) = control_query(
            database, "SELECT run_id FROM sqb_runs WHERE parent_run_id=?", run_id
        )
        # The member rebuilds the function its model calls, as a rerun of the job alone does.
        assert started_and_frozen_functions(database, child) == (
            ["udf:order_double"],
            ["udf:order_double"],
        ), worker.log.read_text()
    with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
        assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        WorkerExecutionTestCase(
            description="a retry on the run's local DuckDB file is queued mid-run and starts once the run ends",
            model_sql="SELECT 11 AS amount",
            warehouse_query="SELECT count(*) FROM slow_totals",
            expected_status="failed",
            expected_rows=[(1,)],
            launcher_settings={"max_workers": 2},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_job_with_retry_on_a_local_file_when_a_node_fails_mid_run_then_its_retry_is_queued_at_once_and_starts_after_the_run(
    test_case: WorkerExecutionTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    edge_cases: Path = Path("benchmarks/duckshop/edge_cases/orchestration")
    test_case = replace(
        test_case,
        files={
            "sql/models/broken_orders.sql": (edge_cases / "rerun_from_failure.sql").read_text(),
            "sql/models/slow_totals.sql": (edge_cases / "mid_run_retry_slow.sql").read_text(),
            "orchestration/jobs/annual_orders_job.toml": (
                'name = "annual_orders_job"\n'
                'description = "Orders and a slow total."\n'
                'select = "broken_orders slow_totals"\n\n'
                "[retry]\nattempts = 2\ndelay_seconds = 0\n"
            ),
        },
    )
    with scheduled_worker(tmp_path, monkeypatch, test_case) as worker:
        source: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        assert source["status"] == test_case.expected_status, worker.log.read_text()
        with sqlite3.connect(worker.control_store) as control:
            retries: list[tuple[str, str, str]] = control.execute(
                "SELECT run_id, selection_json, queued_at FROM sqb_runs "
                "WHERE rerun_of_run_id=? AND requested_by='system:retry'",
                (source["run_id"],),
            ).fetchall()
        assert len(retries) == 1, retries
        retry_id, selection, queued_at = retries[0]
        ended: datetime = datetime.fromisoformat(source["ended_at"])
        assert json.loads(selection) == ["model:broken_orders"]
        assert datetime.fromisoformat(queued_at) < ended, (
            f"the retry was queued at {queued_at}, after its run ended at {ended}"
        )
        retried: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, run_id=retry_id
        )
        assert retried["status"] == "failed"
        assert datetime.fromisoformat(retried["started_at"]) >= ended, (
            f"the retry started at {retried['started_at']}, before its run on the same file "
            f"ended at {ended}"
        )
        with sqlite3.connect(worker.control_store) as control:
            assert control.execute(
                "SELECT count(*) FROM sqb_runs WHERE requested_by='system:retry'"
            ).fetchone() == (1,), "broken_orders used its one retry"
            assert control.execute("SELECT count(*) FROM sqb_write_claims").fetchone() == (0,)
        with duckdb.connect(str(worker.project / "warehouse.duckdb"), read_only=True) as warehouse:
            assert warehouse.sql(test_case.warehouse_query).fetchall() == test_case.expected_rows
