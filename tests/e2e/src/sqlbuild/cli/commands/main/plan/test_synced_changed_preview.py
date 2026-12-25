"""A location previewing `--changed` from a synced Snowflake warehouse runs only what changed.

The DuckShop changed-builds project reads every input through `__source` and `__ref`. A location
serves it on Snowflake, where no warehouse answers, so it plans from the synced copy that
`benchmarks/duckshop-10k/synced_state.py` writes with the planner's own hashes: a model that read
its inputs only through those calls runs only when it, or something it reads, changed.
"""

import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import CHANGED_BUILDS_FIXTURE
from tests.e2e.src.sqlbuild.cli.commands.main.plan._test_types import (
    SyncedChangedPreviewE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.plan.helpers import (
    DUCKSHOP_10K_GENERATOR,
    DUCKSHOP_10K_SETUP_SECONDS,
    mirror_synced_state,
    published_keys,
    served_duckshop_location,
    timed_plan,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project

_PROJECT_TOML: str = """name = "changed_builds"
adapter = "snowflake"
default_target = "dev"

# Placeholders only: nothing connects, so the location plans from its synced copy.
[connections.warehouse]
account = "example-account"
user = "example_user"
role = "EXAMPLE_ROLE"
warehouse = "EXAMPLE_WH"

[targets.dev]
connection = "warehouse"
database = "SHOP"
schema = "DEV"
"""


@pytest.mark.parametrize(
    "test_case",
    [
        SyncedChangedPreviewE2ETestCase(
            description="nothing changed since the warehouse was built",
            edited_arguments=(),
            expected_runs=frozenset(),
        ),
        SyncedChangedPreviewE2ETestCase(
            description="staged orders built with an older definition",
            edited_arguments=("--edited", "model:stg_orders"),
            expected_runs=frozenset({"model:stg_orders", "model:customer_orders"}),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_synced_snowflake_warehouse_when_previewing_changed_then_only_changed_models_and_their_readers_run(
    test_case: SyncedChangedPreviewE2ETestCase, tmp_path: Path
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="project",
        repo_files={
            path.relative_to(CHANGED_BUILDS_FIXTURE).as_posix(): path.read_text(encoding="utf-8")
            for path in sorted(CHANGED_BUILDS_FIXTURE.glob("sql/*/*"))
        }
        | {"sqlbuild_project.toml": _PROJECT_TOML},
    )
    capture: Path = tmp_path / "capture"
    batches_path: Path = tmp_path / "synced_state.json"
    with served_duckshop_location(
        tmp_path / "served", project, env={"SQLBUILD_PLANNER_CAPTURE_DIR": str(capture)}
    ) as served:
        _ = timed_plan(served, [], {})
        written: subprocess.CompletedProcess[str] = subprocess.run(
            (
                sys.executable,
                str(DUCKSHOP_10K_GENERATOR / "synced_state.py"),
                str(served.control),
                str(next(capture.glob("*plan_output.json"))),
                str(batches_path),
                "--changed-share",
                "0",
                "--database",
                "SHOP",
                "--schema",
                "DEV",
                *test_case.edited_arguments,
            ),
            capture_output=True,
            text=True,
            check=False,
            timeout=DUCKSHOP_10K_SETUP_SECONDS,
        )
        assert written.returncode == 0, written.stdout + written.stderr
        batches: dict[str, list[dict[str, Any]]] = json.loads(batches_path.read_text())
        mirror_synced_state(served, batches)
        _, document = timed_plan(served, published_keys(served.control), {"changed": True})

    assert document.get("error") is None, document.get("error")
    runs: dict[str, str] = {run["node"]: run["reason"] for run in document["changed"]["runs"]}
    assert frozenset(runs) == test_case.expected_runs, runs
