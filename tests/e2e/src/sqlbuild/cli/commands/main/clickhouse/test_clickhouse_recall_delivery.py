"""A serving location copies a finished server run's Recall into a ClickHouse Recall store once."""

from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseRecallDeliveryTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import recall_store_toml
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
