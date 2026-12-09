"""A location's runtime names each step of a plan as it starts, for every kind of plan, before it replies."""

import json
import subprocess
import sys
from pathlib import Path
from uuid import uuid4

import duckdb
import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    RuntimePlanStepsTestCase,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files

_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "orders"\nadapter = "duckdb"\n'
        '[connections.local]\ndatabase = "warehouse.duckdb"\n'
        '[targets.development]\nschema = "main"\n'
        "[targets.development.clone]\nallow_as_clone_destination = true\n"
        '[targets.production]\nschema = "prod"\n'
        "[targets.production.clone]\nallow_as_clone_origin = true\n"
        "[janitor]\nenabled = true\ndelete_tracked_only = false\n"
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
        RuntimePlanStepsTestCase(
            description="a build planned from the synced copy",
            command=["plan", "--target", "development", "--json", "--no-color"],
            previews="build",
            expected_steps=[
                "Loading the synced warehouse state",
                "Discovering the project",
                "Compiling the project",
                "Reading warehouse state",
                "Detecting changes",
                "Checking source freshness",
                "Building plan entries",
                "Preparing test fixtures",
                "Assembling the plan",
                "Writing the plan",
            ],
        ),
        RuntimePlanStepsTestCase(
            description="a clone, which compiles the project once for each target",
            command=["clone", "--to", "development", "--from", "production", "--no-color"],
            previews="clone",
            expected_steps=[
                "Discovering the project",
                "Connecting to the warehouse",
                "Compiling the project for production",
                "Compiling the project for development",
                "Reading warehouse state",
                "Building plan entries",
            ],
        ),
        RuntimePlanStepsTestCase(
            description="a janitor",
            command=["janitor", "--target", "development", "--json", "--no-color"],
            previews="janitor",
            expected_steps=[
                "Discovering the project",
                "Compiling the project",
                "Connecting to the warehouse",
                "Reading warehouse state",
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_plan_request_when_the_location_runtime_plans_it_then_each_step_is_named_in_order_before_the_plan(
    test_case: RuntimePlanStepsTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=_PROJECT_FILES)
    with duckdb.connect(project / "warehouse.duckdb") as warehouse:
        _ = warehouse.execute("CREATE SCHEMA prod; CREATE TABLE prod.orders AS SELECT 7 AS amount")
    copy: Path = tmp_path / "copy.json"
    _ = copy.write_text(json.dumps(_EMPTY_COPY))
    request: dict[str, object] = {
        "plan": {
            "argv": ["--project-dir", str(project), *test_case.command],
            "select": [],
            "previews": test_case.previews,
            "copy": str(copy),
            "version": "v1",
            "consumption": False,
            "jobs": {},
            "given": [],
            "upstream": [],
            "project_dir": str(project),
            "target": "development",
        }
    }
    runtime: subprocess.CompletedProcess[str] = subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project),
            "location",
            "runtime",
            "--server",
            "http://127.0.0.1:1",
            "--location-id",
            str(uuid4()),
            "--target",
            "development",
        ],
        input=json.dumps(request) + "\n",
        capture_output=True,
        text=True,
        timeout=120,
        check=False,
    )
    lines: list[str] = runtime.stdout.splitlines()
    steps: list[str] = [json.loads(line)["plan_progress"]["step"] for line in lines[:-1]]
    reply: dict[str, object] = json.loads(lines[-1])

    assert steps == test_case.expected_steps, runtime.stderr
    assert reply["exit_code"] == 0, runtime.stderr
