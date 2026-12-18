"""A location's runtime pauses Python's cyclic garbage collector while it plans, then resumes it and frees the plan's cyclic garbage before it replies, failed or not."""

import json
from pathlib import Path
from subprocess import CompletedProcess

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    RuntimePlanCollectorTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    location_runtime,
    runtime_plan_member,
    runtime_plan_project,
    runtime_plan_shared,
)

_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n'
        '[connections.local]\ndatabase = "warehouse.duckdb"\n'
        '[targets.development]\nschema = "main"\n'
    ),
    "sql/models/orders.sql": (
        "MODEL (description 'Orders.', materialized table);\nSELECT 1 AS amount\n"
    ),
}
_EMPTY_COPY: dict[str, object] = {
    "synced_at": None,
    "relations": [],
    "fingerprints": [],
    "latest_runs": [],
    "observations": [],
    "version": "v1",
}


@pytest.mark.parametrize(
    "test_case",
    [
        RuntimePlanCollectorTestCase(
            description="a plan that compiles",
            asset_tail="",
            expected_plan=True,
        ),
        RuntimePlanCollectorTestCase(
            description="a plan whose compile raises",
            asset_tail="raise RuntimeError('refused order 17')\n",
            expected_plan=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_two_plan_requests_when_the_location_runtime_plans_them_then_the_collector_pauses_for_each_and_frees_its_garbage_before_the_next(
    test_case: RuntimePlanCollectorTestCase, tmp_path: Path
) -> None:
    states: Path = tmp_path / "collector"
    project: Path = runtime_plan_project(
        tmp_path,
        {
            **_PROJECT_FILES,
            "python/nodes/assets/score_orders/asset.py": (
                "import atexit\nimport gc\n\n"
                "from sqlbuild.assets import asset\n\n\n"
                "def record(moment):\n"
                f"    with open({str(states)!r}, 'a') as states:\n"
                "        states.write(f'{moment} {gc.isenabled()}\\n')\n\n\n"
                "class Cycle:\n"
                "    def __del__(self):\n"
                "        record('collected')\n\n\n"
                "cycle = Cycle()\n"
                "cycle.self = cycle\n"
                "del cycle\n"
                "record('planning')\n"
                "atexit.register(record, 'exiting')\n"
                f"{test_case.asset_tail}\n\n"
                "@asset(description='Scores orders.')\n"
                "def score_orders(ctx):\n"
                "    return 17\n"
            ),
        },
        _EMPTY_COPY,
    )
    request: dict[str, object] = {
        "plan": {
            **runtime_plan_shared(project),
            **runtime_plan_member(project, ["plan", "--target", "development", "--json"]),
            "previews": "build",
        }
    }
    runtime: CompletedProcess[str] = location_runtime(project, [request, request])
    reply: dict[str, object] = json.loads(runtime.stdout.splitlines()[-1])

    assert ("output" in reply) == test_case.expected_plan, (reply, runtime.stderr)
    assert states.read_text().splitlines() == [
        "planning False",
        "collected True",
        "planning False",
        "collected True",
        "exiting True",
        "exiting True",
    ], runtime.stderr
