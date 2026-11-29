from __future__ import annotations

import json
from collections.abc import Mapping
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.cli.commands.main.loads._test_types import (
    DagsterLoadPassThroughTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.loads.helpers import (
    CliRun,
    dagster_dependencies,
    dagster_key_path,
    run_sqb,
    write_project,
)

_SHOP: str = """load:
  name: shop
  kind: files
  connection: landing
  path: orders/
  format: csv
  table_name: shop__orders
  depends_on: [load:landing]
sources:
  - name: shop__orders
    description: Orders
"""
_LANDING: str = """load:
  name: landing
  kind: files
  connection: landing
  path: returns/
  format: csv
  table_name: landing__returns
  depends_on: [asset:export_orders]
sources:
  - name: landing__returns
    description: Returns
"""
_EXPORT_ORDERS: str = '''from sqlbuild.assets import asset


@asset()
def export_orders(ctx):
    """Export orders where the loads read them."""
'''
_ORDER_NAMES: str = """MODEL (
  materialized view,
  description "Order names"
);

select * from __source("shop__orders")
"""


@pytest.mark.parametrize(
    "test_case",
    [
        DagsterLoadPassThroughTestCase(
            description="sources a load chain fills depend on the chain's asset",
            expected_dependencies=(
                ("source:landing__returns", "asset:export_orders"),
                ("source:shop__orders", "asset:export_orders"),
                ("model:order_names", "source:shop__orders"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_loads_depending_on_an_asset_when_building_dagster_specs_then_assets_step_past_them(
    test_case: DagsterLoadPassThroughTestCase, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    project_dir: Path = write_project(
        root=tmp_path,
        sources_yml=_SHOP,
        models={"order_names": _ORDER_NAMES},
        files=(
            ("sql/sources/landing.yml", _LANDING),
            ("python/nodes/export_orders/asset.py", _EXPORT_ORDERS),
        ),
    )

    dag_run: CliRun = run_sqb(project_dir=project_dir, args=("dag", "--json"), capsys=capsys)
    dag: Mapping[str, Any] = json.loads(dag_run.stdout)
    nodes: dict[str, Mapping[str, Any]] = {str(node["id"]): node for node in dag["nodes"]}
    dependencies: dict[tuple[str, ...], frozenset[tuple[str, ...]]] = dagster_dependencies(dag)

    assert dag_run.exit_code == 0, dag_run.output
    assert {"load:shop", "load:landing"} <= set(nodes), sorted(nodes)
    assert all(
        dagster_key_path(nodes[upstream]) in dependencies[dagster_key_path(nodes[downstream])]
        for downstream, upstream in test_case.expected_dependencies
    ), dependencies
    assert frozenset().union(*dependencies.values()) <= dependencies.keys(), dependencies
