"""A metric view's export builds in a job group run as a model does: its member waits for the
member that builds the models it reads, and skips the export when they fail."""

from __future__ import annotations

from pathlib import Path
from typing import Any, LiteralString

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    SemanticExportGroupTestCase,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    control_query,
    duckdb_rows,
    scheduled_worker,
    semantic_shop_files,
    wait_for_run,
)

# The shop on the worker's warehouse, its exports in `bi_exports` beside the models in `marts`.
SHOP_PROJECT: str = (
    'name = "semantic_shop"\nadapter = "duckdb"\n'
    '[connections.local]\ndatabase = "warehouse.duckdb"\n'
    '[targets.development]\nschema = "preserve"\n'
    '[defaults]\nschema = "marts"\n'
    "[job_concurrency_limits]\n"
    '[semantic]\ntime_spine = { model = "dim_dates", column = "date_day", granularity = "day" }\n'
)
# The models in one member, the exports SQLMetric generates in another, listed first so only the
# wait between members can start it after the models.
SHOP_GROUP_JOBS: dict[str, str] = {
    "orchestration/jobs/shop_models_job.toml": (
        'name = "shop_models_job"\ndescription = "Seeds and the models the metric views read."\n'
        'select = "*"\nexclude = "tag:sqlmetric_export"\n'
    ),
    "orchestration/jobs/shop_exports_job.toml": (
        'name = "shop_exports_job"\ndescription = "Tables exported from the metric views."\n'
        'select = "tag:sqlmetric_export"\n'
    ),
    "orchestration/job_groups/shop_job_group.toml": (
        'name = "shop_job_group"\ndescription = "Build the shop, then its metric exports."\n'
        'jobs = ["shop_exports_job", "shop_models_job"]\n'
    ),
}
# Revenue by channel from the export, and from the raw seeds under the sales view's filters.
EXPORTED_REVENUE: str = (
    'SELECT "orders__channel", sum("orders.revenue") FROM bi_exports.sales GROUP BY ALL ORDER BY 1'
)
# Whether the exports member started only once the models member had ended.
EXPORTS_AFTER_MODELS: LiteralString = (
    "SELECT e.started_at >= m.ended_at FROM sqb_runs e JOIN sqb_runs m "
    "ON m.parent_run_id = e.parent_run_id AND m.job_key = 'shop_models_job' "
    "WHERE e.parent_run_id=? AND e.job_key = 'shop_exports_job'"
)
SEED_REVENUE: str = (
    "SELECT o.channel, sum(o.net_amount) FROM marts.raw_orders AS o "
    "JOIN marts.raw_customers AS c ON c.customer_id = o.customer_id "
    "WHERE o.status <> 'cancelled' AND NOT c.is_employee GROUP BY ALL ORDER BY 1"
)


@pytest.mark.parametrize(
    "test_case",
    [
        SemanticExportGroupTestCase(
            description="the exports member runs after the models member and exports the view",
            orders_sql='SELECT *\nFROM __seed("raw_orders")',
            expected_group="success",
            expected_members={"shop_exports_job": "success", "shop_models_job": "success"},
            expected_export_nodes=[("model:sales", "success")],
            warehouse_query=EXPORTED_REVENUE,
            expected_query=SEED_REVENUE,
        ),
        SemanticExportGroupTestCase(
            description="a failed models member blocks the exports member, and nothing is exported",
            orders_sql=(
                "SELECT *\nFROM __seed(\"raw_orders\")\nWHERE error('orders failed') IS NULL"
            ),
            expected_group="failed",
            expected_members={"shop_exports_job": "blocked", "shop_models_job": "failed"},
            expected_export_nodes=[("model:sales", "skipped")],
            warehouse_query=(
                "SELECT count(*) FROM information_schema.tables "
                "WHERE table_schema = 'bi_exports' AND table_name = 'sales'"
            ),
            expected_query="SELECT 0",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_splitting_metric_exports_from_their_models_when_it_runs_then_exports_wait_for_them(
    test_case: SemanticExportGroupTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    case: WorkerExecutionTestCase = WorkerExecutionTestCase(
        description=test_case.description,
        model_sql="SELECT 1 AS amount",
        warehouse_query="SELECT 1",
        expected_status="",
        expected_rows=[],
        default_job_files={},
        queued=("shop_job_group",),
        files={"sqlbuild_project.toml": SHOP_PROJECT}
        | semantic_shop_files(test_case.orders_sql)
        | SHOP_GROUP_JOBS,
    )
    with scheduled_worker(tmp_path, monkeypatch, case) as worker:
        database: str = f"sqlite://{worker.control_store}"
        group: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="shop_job_group"
        )
        members: dict[str, str] = dict(
            control_query(
                database,
                "SELECT job_key, status FROM sqb_runs WHERE parent_run_id=? ORDER BY job_key",
                group["run_id"],
            )
        )
        export_nodes: list[tuple[Any, ...]] = control_query(
            database,
            "SELECT n.node_key, n.status FROM sqb_run_nodes n JOIN sqb_runs r ON r.run_id=n.run_id "
            "WHERE r.parent_run_id=? AND r.job_key='shop_exports_job' ORDER BY n.node_key",
            group["run_id"],
        )
        waited: list[tuple[Any, ...]] = control_query(
            database, EXPORTS_AFTER_MODELS, group["run_id"]
        )
        warehouse: Path = worker.project / "warehouse.duckdb"
        rows: list[tuple[Any, ...]] = duckdb_rows(warehouse, test_case.warehouse_query)
        expected_rows: list[tuple[Any, ...]] = duckdb_rows(warehouse, test_case.expected_query)

    assert (group["status"], members, export_nodes, waited, rows) == (
        test_case.expected_group,
        test_case.expected_members,
        test_case.expected_export_nodes,
        [(1,)],
        expected_rows,
    ), worker.log.read_text()
