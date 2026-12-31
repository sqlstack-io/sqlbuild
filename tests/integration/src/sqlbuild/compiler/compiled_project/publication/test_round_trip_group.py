from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    RoundTripGroupTestCase,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    control_query,
    duckdb_rows,
    scheduled_worker,
    wait_for_run,
)

ROUND_TRIP_FIXTURE: Path = Path("benchmarks/duckshop/edge_cases/loads/round_trip")
# The round-trip fixture as a project allowing round trips, its landing folder beside it.
ROUND_TRIP_GROUP_PROJECT: str = (
    'name = "orders"\nadapter = "duckdb"\n'
    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
    '[connections.landing]\nkind = "filesystem"\nroot = "../landing"\n'
    '[targets.development]\nschema = "main"\n'
    "[job_concurrency_limits]\n"
    "[settings]\nallow_warehouse_round_trips = true\n"
)
# The producers in one member, the load and what reads it in another.
ROUND_TRIP_GROUP_JOBS: dict[str, str] = {
    "orchestration/jobs/producers_job.toml": (
        'name = "producers_job"\ndescription = "Prepare, export and publish orders."\n'
        'select = "prepare_orders export_orders publish_orders"\n'
    ),
    "orchestration/jobs/summary_job.toml": (
        'name = "summary_job"\ndescription = "Load the published file and summarise it."\n'
        'select = "load:landed order_summary"\n'
    ),
    "orchestration/job_groups/orders_job_group.toml": (
        'name = "orders_job_group"\ndescription = "Publish orders, then load them."\n'
        'jobs = ["producers_job", "summary_job"]\n'
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        RoundTripGroupTestCase(
            description="the load's member runs after the member that publishes its file",
            export="export_orders.py",
            expected_group="success",
            expected_members={"producers_job": "success", "summary_job": "success"},
            expected_load="success",
            warehouse_query="SELECT id FROM main.order_summary",
            expected_rows=[(42,)],
        ),
        RoundTripGroupTestCase(
            description="a failed export fails its member, blocks the load's, and the load never runs",
            export="failing_export_orders.py",
            expected_group="failed",
            expected_members={"producers_job": "failed", "summary_job": "blocked"},
            expected_load="skipped",
            warehouse_query=(
                "SELECT count(*) FROM information_schema.tables WHERE table_name = 'order_summary'"
            ),
            expected_rows=[(0,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_splitting_a_round_trip_load_from_its_producers_when_it_runs_then_the_load_waits_for_them(
    test_case: RoundTripGroupTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 1 AS amount",
        warehouse_query="SELECT 1",
        expected_status="",
        expected_rows=[],
        default_job_files={},
        queued=("orders_job_group",),
        files={
            "sqlbuild_project.toml": ROUND_TRIP_GROUP_PROJECT,
            "sql/sources/landed_orders.yml": (ROUND_TRIP_FIXTURE / "landed_orders.yml").read_text(),
            **{
                f"sql/models/{name}.sql": (ROUND_TRIP_FIXTURE / f"{name}.sql").read_text()
                for name in ("prepare_orders", "order_summary")
            },
            "python/nodes/export_orders/asset.py": (
                ROUND_TRIP_FIXTURE / test_case.export
            ).read_text(),
            "python/nodes/publish_orders/asset.py": (
                ROUND_TRIP_FIXTURE / "publish_orders.py"
            ).read_text(),
        }
        | ROUND_TRIP_GROUP_JOBS,
    )
    with scheduled_worker(tmp_path, monkeypatch, case) as worker:
        database: str = f"sqlite://{worker.control_store}"
        group: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="orders_job_group"
        )
        members: dict[str, str] = dict(
            control_query(
                database,
                "SELECT job_key, status FROM sqb_runs WHERE parent_run_id=? ORDER BY job_key",
                group["run_id"],
            )
        )
        load: list[tuple[Any, ...]] = control_query(
            database,
            "SELECT n.status FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id "
            "WHERE r.parent_run_id=? AND n.node_key='load:landed'",
            group["run_id"],
        )
        summary: list[tuple[Any, ...]] = duckdb_rows(
            worker.project / "warehouse.duckdb", test_case.warehouse_query
        )

    assert (group["status"], members, load, summary) == (
        test_case.expected_group,
        test_case.expected_members,
        [(test_case.expected_load,)],
        test_case.expected_rows,
    ), worker.log.read_text()
