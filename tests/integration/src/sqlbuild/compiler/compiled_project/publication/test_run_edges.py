"""A run's lineage on a real server holds every edge `sqb dag` draws between the run's nodes."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    RunEdgesTestCase,
    WorkerExecutionTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    dag_edges_within,
    scheduled_worker,
    signed_in_admin,
    wait_for_run,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.person.helpers import (
    person_read,
)
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files


@pytest.mark.parametrize(
    "test_case",
    [
        RunEdgesTestCase(
            description="python nodes feeding and reading sources, a seed, models, items and a check",
            worker=WorkerExecutionTestCase(
                description="every kind of node",
                model_sql=(
                    'SELECT s.order_id FROM __source("raw_shipments") AS s CROSS JOIN __seed("order_codes") '
                    'UNION ALL SELECT order_id FROM __source("uploaded_orders")'
                ),
                warehouse_query="SELECT count(*) FROM order_view",
                expected_status="success",
                expected_rows=[(2,)],
                files={
                    "sql/sources/shipments.yml": Path(
                        "benchmarks/duckshop/edge_cases/orchestration/intermediate_loader_sources.yml"
                    ).read_text(),
                    **node_module_files(
                        "python/nodes/loaders/shipments.py",
                        Path(
                            "benchmarks/duckshop/edge_cases/orchestration/intermediate_loader_sources.py"
                        ).read_text(),
                    ),
                    "sql/sources/uploads.yml": (
                        "sources:\n  - name: uploaded_orders\n"
                        "    description: Uploaded orders.\n    managed: true\n"
                    ),
                    **node_module_files(
                        "python/nodes/upload.py",
                        "from sqlbuild.assets import asset\n\n\n@asset()\n"
                        'def upload(ctx):\n    """Upload the orders file."""\n',
                    ),
                    **node_module_files(
                        "python/nodes/loaders/uploaded.py",
                        "from python.nodes.upload import upload\n"
                        "from sqlbuild.loaders import loader\n\n\n"
                        "@loader(write_strategy='replace', depends_on=[upload])\n"
                        'def uploaded_orders(ctx):\n    """Orders from the upload."""\n'
                        "    return [{'order_id': 1}]\n",
                    ),
                    **node_module_files(
                        "python/nodes/reconcile.py",
                        "from python.nodes.loaders.shipments import stage_shipments\n"
                        "from sqlbuild.assets import asset\n\n\n"
                        "@asset(depends_on=[stage_shipments])\n"
                        'def reconcile(ctx):\n    """Reconcile the staged shipments."""\n',
                    ),
                    "sql/seeds/order_codes.csv": "code\nA\n",
                    "sql/seeds/order_codes.yml": (
                        "seeds:\n  - name: order_codes\n    description: Order codes.\n"
                        "    columns:\n      - name: code\n        type: VARCHAR\n"
                    ),
                    "sql/models/order_view.sql": (
                        "MODEL (description 'Orders as a view.', materialized view);\n"
                        'SELECT order_id FROM __ref("orders")\n'
                    ),
                    **node_module_files(
                        "python/nodes/export.py",
                        "from sqlbuild.assets import asset\nfrom sqlbuild.refs import model\n\n\n"
                        "@asset(depends_on=model('order_view'))\n"
                        'def export(ctx):\n    """Export the orders."""\n',
                    ),
                    **node_module_files(
                        "python/nodes/notify.py",
                        "from python.nodes.export import export\n"
                        "from sqlbuild.assets import asset\n\n\n@asset(depends_on=[export])\n"
                        'def notify(ctx):\n    """Say the export is ready."""\n',
                    ),
                    **node_module_files(
                        "python/nodes/fulfil.py",
                        "from sqlbuild.assets import asset\n"
                        "from sqlbuild.discovery import Discovered, Item, discover\n"
                        "from sqlbuild.refs import model\n\n\n@discover\n"
                        'def plan():\n    """The orders to fulfil."""\n'
                        "    return Discovered(items=[Item(id='a')])\n\n\n"
                        "@asset(for_each=plan, depends_on=model('orders'))\n"
                        'def fulfil(ctx):\n    """Fulfil an order."""\n',
                    ),
                    **node_module_files(
                        "python/nodes/present.py",
                        "from sqlbuild.checks import check\nfrom sqlbuild.refs import model\n\n\n"
                        "@check(depends_on=model('orders'))\n"
                        'def orders_present(ctx):\n    """Orders exist."""\n',
                    ),
                },
                default_job_files={
                    "orchestration/jobs/annual_orders_job.toml": (
                        'name = "annual_orders_job"\n'
                        'description = "Build every kind of node."\n'
                        'select = "+notify +fulfil +orders_present +reconcile"\n'
                    )
                },
            ),
            dag_keys={
                "loader:stage_shipments": "source:stage_shipments",
                "asset:fulfil[*]": "asset:fulfil[a]",
            },
            expected_edges=[
                ("asset:export", "asset:notify"),
                ("asset:upload", "source:uploaded_orders"),
                ("model:order_view", "asset:export"),
                ("model:orders", "asset:fulfil[a]"),
                ("model:orders", "model:order_view"),
                ("seed:order_codes", "model:orders"),
                ("source:raw_shipments", "model:orders"),
                ("source:stage_shipments", "asset:reconcile"),
                ("source:stage_shipments", "source:raw_shipments"),
                ("source:uploaded_orders", "model:orders"),
            ],
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_run_of_every_node_kind_when_its_lineage_is_read_then_it_matches_the_dag(
    test_case: RunEdgesTestCase, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with scheduled_worker(
        tmp_path,
        monkeypatch,
        test_case.worker,
        server_arguments=("--password-origin", "https://control.example.com"),
    ) as worker:
        session: tuple[str, str] = signed_in_admin(worker)
        run: dict[str, Any] = wait_for_run(
            worker.api, worker.process, worker.log, job_key="annual_orders_job"
        )
        runs: str = f"/api/control/locations/{worker.api.location_id}/targets/development/runs"
        nodes: set[str] = {
            node["node_key"]
            for node in person_read(worker.api, f"{runs}/{run['run_id']}/nodes", session=session)
        }
        edges: list[tuple[str, str]] = sorted(
            (edge["from"], edge["to"])
            for edge in person_read(worker.api, f"{runs}/{run['run_id']}/edges", session=session)
        )
    assert edges == test_case.expected_edges, sorted(nodes)
    assert set(edges) == dag_edges_within(worker.project, nodes, test_case.dag_keys)
