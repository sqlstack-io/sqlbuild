"""A serving location copies a finished server run's Recall into a ClickHouse Recall store once."""

import subprocess
from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseRecallDeliveryTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    duplicated_rows,
    execute_clickhouse_sql,
    fetch_clickhouse_rows,
    recall_store_toml,
    write_recall_project,
)
from tests.integration.src.sqlbuild.cli.recall.helpers import run as run_recall_project
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    recall_delivery_invocations,
    scheduled_worker,
    target_recall_copies,
    target_recall_events,
    wait_for_recall_delivery,
    wait_for_run,
)

WAREHOUSE_PROJECT: str = (
    'name = "orders"\nadapter = "duckdb"\n'
    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
    '[targets.development]\nconnection = "local"\nschema = "main"\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseRecallDeliveryTestCase(
            "a ClickHouse store",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            expected_copies=1,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_finished_server_run_when_its_location_delivers_to_clickhouse_then_the_store_holds_it_once(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    clickhouse_e2e_config: dict[str, object],
    recall_database: str,
    test_case: ClickHouseRecallDeliveryTestCase,
) -> None:
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    project: str = WAREHOUSE_PROJECT + recall_store_toml(
        config=clickhouse_e2e_config, database=recall_database
    )
    case: ClickHouseRecallDeliveryTestCase = replace(
        test_case, files={"sqlbuild_project.toml": project}
    )
    with scheduled_worker(tmp_path, monkeypatch, case, serve_location=True) as worker:
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        listed: set[str] = recall_delivery_invocations(worker)
        reports: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, 0, lambda report: report["missing"] == 0 and report["delivered"] > 0
        )
        assert sum(report["delivered"] for report in reports) == len(listed), reports
        expected: dict[str, int] = dict.fromkeys(listed, test_case.expected_copies)
        assert target_recall_copies(worker.project, listed) == expected
        assert target_recall_events(worker.project, listed) > 0
        # A later pass finds the store's invocations rows through its own anti-join and copies nothing.
        settled: list[dict[str, Any]] = wait_for_recall_delivery(
            worker, len(reports), lambda report: report["missing"] == 0
        )
        assert settled[-1]["delivered"] == 0, settled
        assert target_recall_copies(worker.project, listed) == expected


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseRecallDeliveryTestCase(
            "a ClickHouse store whose events table refuses writes",
            "SELECT 17 AS amount",
            "SELECT amount FROM orders",
            "success",
            [(17,)],
            expected_copies=1,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_store_table_refusing_writes_when_delivering_then_the_invocation_stays_missing_until_it_is_whole(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    clickhouse_e2e_config: dict[str, object],
    recall_database: str,
    test_case: ClickHouseRecallDeliveryTestCase,
) -> None:
    seeded: subprocess.CompletedProcess[bytes] = run_recall_project(
        write_recall_project(
            parent=tmp_path / "seed", config=clickhouse_e2e_config, database=recall_database
        ),
        "build",
    )
    assert seeded.returncode == 0, seeded.stderr.decode(errors="replace")
    refuse: str = f"ALTER TABLE {recall_database}.recall_events ADD CONSTRAINT refuse CHECK 0 = 1"
    execute_clickhouse_sql(config=clickhouse_e2e_config, statements=(refuse,))
    monkeypatch.setenv("SQLBUILD_RECALL_DELIVERY_SECONDS", "2")
    project: str = WAREHOUSE_PROJECT + recall_store_toml(
        config=clickhouse_e2e_config, database=recall_database
    )
    case: ClickHouseRecallDeliveryTestCase = replace(
        test_case, files={"sqlbuild_project.toml": project}
    )
    with scheduled_worker(tmp_path, monkeypatch, case, serve_location=True) as worker:
        run: dict[str, Any] = wait_for_run(worker.api, worker.process, worker.log)
        assert run["status"] == test_case.expected_status, worker.log.read_text()
        listed: set[str] = recall_delivery_invocations(worker)
        refused: list[dict[str, Any]] = wait_for_recall_delivery(
            worker,
            0,
            lambda report: report["missing"] > 0 and "code: 469" in str(report.get("error")),
        )
        held: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql=f"SELECT count() FROM {recall_database}.recall_invocations "
            f"WHERE invocation_id IN ({', '.join(repr(i) for i in sorted(listed))})",
        )
        assert held == ((0,),), refused
        execute_clickhouse_sql(
            config=clickhouse_e2e_config,
            statements=(f"ALTER TABLE {recall_database}.recall_events DROP CONSTRAINT refuse",),
        )
        wait_for_recall_delivery(worker, len(refused), lambda report: report["missing"] == 0)
        expected: dict[str, int] = dict.fromkeys(listed, test_case.expected_copies)
        assert target_recall_copies(worker.project, listed) == expected
        assert target_recall_events(worker.project, listed) > 0
        # The refused pass wrote other tables before the events batch failed; its rerun adds no copies.
        duplicated: dict[str, int] = duplicated_rows(clickhouse_e2e_config, recall_database, listed)
        assert duplicated == dict.fromkeys(duplicated, 0), duplicated
