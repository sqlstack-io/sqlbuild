"""A worker writes its Recall to a ClickHouse store while it runs, and its serving location copies
what the worker missed once."""

from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseRecallDeliveryTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    delivery_flushes,
    execute_clickhouse_sql,
    fetch_clickhouse_rows,
    live_worker_headers,
    orchestrated_headers,
    recall_store_toml,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    ending_at_risk_project,
    hold_writer_as_run_ends,
    recall_delivery_invocations,
    recall_delivery_reports,
    scheduled_worker,
    target_recall_copies,
    target_recall_events,
    wait_for_recall_delivery,
    wait_for_run,
)
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

WAREHOUSE_PROJECT: str = (
    'name = "orders"\nadapter = "duckdb"\n'
    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
    '[targets.development]\nconnection = "local"\nschema = "main"\n'
)
_BLOCKED_ASSET: str = '''\
import pathlib
import time

from sqlbuild.assets import AssetContext, asset

RELEASE = pathlib.Path({release!r})


@asset(tags=["steps"])
def stream_steps(ctx: AssetContext):
    """Print a step, then wait until the test lets the asset finish."""
    print("step 1 of 2", flush=True)
    deadline = time.monotonic() + 60
    while not RELEASE.exists():
        if time.monotonic() > deadline:
            raise TimeoutError("the test never released the asset")
        time.sleep(0.05)
'''
_STEPS_JOB: dict[str, str] = {
    "orchestration/jobs/steps_job.toml": (
        'name = "steps_job"\ndescription = "Run the steps."\nselect = "stream_steps"\n'
    )
}


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseRecallDeliveryTestCase(
            "a ClickHouse store the worker reaches",
            "SELECT 17 AS amount",
            "",
            "success",
            [],
            expected_copies=1,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_whose_target_stores_recall_in_clickhouse_when_it_runs_then_rows_land_before_the_run_ends_once(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    clickhouse_e2e_config: dict[str, object],
    recall_database: str,
    test_case: ClickHouseRecallDeliveryTestCase,
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    release: Path = tmp_path / "release"
    project: str = WAREHOUSE_PROJECT + recall_store_toml(
        config=clickhouse_e2e_config, database=recall_database
    )
    case: ClickHouseRecallDeliveryTestCase = replace(
        test_case,
        files={
            "sqlbuild_project.toml": project,
            **node_module_files(
                "python/nodes/steps.py", _BLOCKED_ASSET.format(release=str(release))
            ),
        },
        default_job_files=_STEPS_JOB,
    )
    with scheduled_worker(tmp_path, monkeypatch, case, serve_location=True) as worker:
        _ = wait_for_run(
            worker.api,
            worker.process,
            worker.log,
            pending=frozenset({"queued", "launched"}),
            job_key="steps_job",
        )
        # The worker's header reaches the store while its asset still waits to be released.
        assert (
            live_worker_headers(
                config=clickhouse_e2e_config, database=recall_database, worker=worker
            )
            > 0
        )
        release.touch()
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="steps_job"
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        listed: set[str] = recall_delivery_invocations(worker)
        reports: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, 0, lambda report: report["missing"] == 0
        )
        expected: dict[str, int] = dict.fromkeys(listed, test_case.expected_copies)
        assert target_recall_copies(worker.project, listed) == expected
        assert target_recall_events(worker.project, listed) > 0
        assert delivery_flushes(clickhouse_e2e_config, recall_database, listed) == {
            1: 5 * len(listed)
        }
        # The live copies carry the server's invocation IDs and are whole, so the location copies none again.
        assert orchestrated_headers(clickhouse_e2e_config, recall_database) == listed
        assert sum(report["delivered"] for report in reports) == 0, reports
        # The live copy names the command the run ran, not the worker process's own.
        named: set[tuple[object, ...]] = set(
            fetch_clickhouse_rows(
                config=clickhouse_e2e_config,
                sql=f"SELECT 'header', command, subcommand FROM {recall_database}.recall_invocations "
                "FINAL WHERE invocation_id LIKE 'worker/%' UNION ALL "
                f"SELECT 'heartbeat', command, subcommand FROM {recall_database}.recall_heartbeats "
                "FINAL WHERE invocation_id LIKE 'worker/%' AND command IS NOT NULL",
            )
        )
        assert named == {("header", "build", None), ("heartbeat", "build", None)}


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseRecallDeliveryTestCase(
            "a ClickHouse store whose events table starts refusing writes mid-run",
            "SELECT 17 AS amount",
            "",
            "success",
            [],
            expected_copies=1,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_store_table_refusing_a_live_batch_when_delivering_then_the_location_recopies_the_invocation_whole(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    clickhouse_e2e_config: dict[str, object],
    recall_database: str,
    test_case: ClickHouseRecallDeliveryTestCase,
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    release: Path = tmp_path / "release"
    project: str = WAREHOUSE_PROJECT + recall_store_toml(
        config=clickhouse_e2e_config, database=recall_database
    )
    case: ClickHouseRecallDeliveryTestCase = replace(
        test_case,
        files={
            "sqlbuild_project.toml": project,
            **node_module_files(
                "python/nodes/steps.py", _BLOCKED_ASSET.format(release=str(release))
            ),
        },
        default_job_files=_STEPS_JOB,
    )
    refuse: str = f"ALTER TABLE {recall_database}.recall_events ADD CONSTRAINT refuse CHECK 0 = 1"
    with scheduled_worker(tmp_path, monkeypatch, case, serve_location=True) as worker:
        _ = wait_for_run(
            worker.api,
            worker.process,
            worker.log,
            pending=frozenset({"queued", "launched"}),
            job_key="steps_job",
        )
        live: int = live_worker_headers(
            config=clickhouse_e2e_config, database=recall_database, worker=worker
        )
        execute_clickhouse_sql(config=clickhouse_e2e_config, statements=(refuse,))
        release.touch()
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="steps_job"
        )
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        listed: set[str] = recall_delivery_invocations(worker)
        assert live == len(listed), worker.log.read_text()[-4000:]
        refused: list[dict[str, Any]] = wait_for_recall_delivery(
            worker,
            0,
            lambda report: report["missing"] > 0 and "code: 469" in str(report.get("error")),
        )
        # The worker's live copy stopped at the refused events batch, so it wrote no delivery row.
        assert delivery_flushes(clickhouse_e2e_config, recall_database, listed) == {}, refused
        execute_clickhouse_sql(
            config=clickhouse_e2e_config,
            statements=(f"ALTER TABLE {recall_database}.recall_events DROP CONSTRAINT refuse",),
        )
        copied: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, len(refused), lambda report: report["missing"] == 0
        )
        assert sum(report["delivered"] for report in copied[len(refused) :]) == len(listed)
        expected: dict[str, int] = dict.fromkeys(listed, test_case.expected_copies)
        assert target_recall_copies(worker.project, listed) == expected
        assert target_recall_events(worker.project, listed) > 0
        # The location recopied the whole invocation, ending with the server's complete delivery rows.
        assert delivery_flushes(clickhouse_e2e_config, recall_database, listed) == {
            1: 5 * len(listed)
        }


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseRecallDeliveryTestCase(
            "a ClickHouse store, the control store's writer held from just before the run ends",
            "SELECT 17 AS amount",
            "",
            "success",
            [],
            heartbeat_seconds="0.5",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_worker_whose_ending_is_dropped_when_its_run_completes_then_the_clickhouse_store_reads_it_completed(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    clickhouse_e2e_config: dict[str, object],
    recall_database: str,
    test_case: ClickHouseRecallDeliveryTestCase,
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    monkeypatch.setenv("SQLBUILD_RECALL_HEARTBEAT_SECONDS", test_case.heartbeat_seconds)
    marker: Path = tmp_path / "ending.csv"
    files, job = ending_at_risk_project(
        WAREHOUSE_PROJECT
        + recall_store_toml(config=clickhouse_e2e_config, database=recall_database),
        marker,
    )
    case: ClickHouseRecallDeliveryTestCase = replace(test_case, files=files, default_job_files=job)
    with scheduled_worker(tmp_path, monkeypatch, case, serve_location=True) as worker:
        hold_writer_as_run_ends(worker, marker)
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        listed: set[str] = recall_delivery_invocations(worker)
        # The second pass to finish after the run ended started after it, so it saw the run.
        ended: int = len(recall_delivery_reports(worker)) + 1
        _ = wait_for_recall_delivery(worker, ended, lambda report: report["missing"] == 0)
        names: str = ", ".join(f"'{invocation}'" for invocation in sorted(listed))
        rows: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql=f"SELECT i.status, e.producers FROM {recall_database}.invocations AS i "
            f"LEFT JOIN (SELECT invocation_id, groupArray(producer) AS producers FROM "
            f"{recall_database}.recall_events FINAL WHERE event_type IN "
            f"('invocation_completed', 'invocation_failed') GROUP BY invocation_id) AS e "
            f"ON e.invocation_id = i.invocation_id WHERE i.invocation_id IN ({names})",
        )
        assert sorted(rows) == [("completed", ["scheduler"])] * len(listed), worker.log.read_text()
        # A cancelled worker ending the store holds beside the reported one never outranks it.
        execute_clickhouse_sql(
            config=clickhouse_e2e_config,
            statements=(
                f"INSERT INTO {recall_database}.recall_events SELECT * REPLACE ("
                "concat('conflicting-', invocation_id) AS event_id, "
                "'invocation_failed' AS event_type, 'sqlbuild' AS producer, "
                "100000 AS invocation_sequence, occurred_at + INTERVAL 1 HOUR AS occurred_at, "
                "'{\"signal_number\": 15}' AS payload) "
                f"FROM {recall_database}.recall_events FINAL WHERE invocation_id IN ({names}) "
                "AND producer = 'scheduler'",
            ),
        )
        shown: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql=f"SELECT status FROM {recall_database}.invocations WHERE invocation_id IN ({names})",
        )
        assert sorted(shown) == [("completed",)] * len(listed)
