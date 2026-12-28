"""A location's runtime names each step of a plan as it starts, for every kind of plan, before it replies, and plans nothing more once its server stops waiting; a janitor it plans from a copy that has not yet synced every state table leaves each one the copy doesn't list unknown."""

import json
import re
from pathlib import Path
from typing import Any

import pytest

from tests.integration.src.sqlbuild.compiler.compiled_project.publication._test_types import (
    RuntimeGroupCompileTestCase,
    RuntimeGroupFreshnessTestCase,
    RuntimeGroupStopTestCase,
    RuntimeJanitorCopyTestCase,
    RuntimePlanStepsTestCase,
    RuntimePlanStopTestCase,
    RuntimeRefusedPlanTestCase,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.publication.helpers import (
    runtime_plan_document,
    runtime_plan_member,
    runtime_plan_project,
    runtime_plan_replies,
    runtime_plan_shared,
)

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

# The state tables whose history a DuckDB janitor prunes; it collects no run costs.
_STATE_TABLES: list[str] = [
    "_sqlbuild_audit_results",
    "_sqlbuild_consumption",
    "_sqlbuild_fingerprints",
    "_sqlbuild_observations",
    "_sqlbuild_source_freshness",
]


_HELD_STEPS: list[dict[str, object]] = [
    {"step": "Reading warehouse state"},
    {"step": "Detecting changes"},
    {"step": "Checking source freshness"},
    {"step": "Building plan entries"},
    {"step": "Preparing test fixtures"},
    {"step": "Assembling the plan"},
    {"step": "Writing the plan"},
]


_REFUSED: str = (
    "the location published a newer version than version 7 while this plan waited; plan again"
)


_FRESHNESS_FILES: dict[str, str] = {
    **_PROJECT_FILES,
    "sql/sources/raw.yml": (
        "sources:\n"
        + "".join(
            f"  - name: raw_{name}\n    description: Synthetic {name}.\n    schema: raw\n"
            f"    table: {name}\n    freshness:\n      strategy: column\n"
            "      column: load_id\n      type: integer\n"
            for name in ("orders", "refunds")
        )
    ),
    "sql/models/staged_orders.sql": (
        "MODEL (description 'Staged orders.', materialized table);\n"
        'SELECT load_id FROM __source("raw_orders")\n'
    ),
    "sql/models/staged_refunds.sql": (
        "MODEL (description 'Staged refunds.', materialized table);\n"
        'SELECT load_id FROM __source("raw_refunds")\n'
    ),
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
            description="a clone planned from the synced copy, compiled once for each target",
            command=["clone", "--to", "development", "--from", "production", "--no-color"],
            previews="clone",
            expected_steps=[
                "Loading the synced warehouse state",
                "Discovering the project",
                "Compiling the project for production",
                "Compiling the project for development",
                "Reading warehouse state",
                "Building plan entries",
            ],
        ),
        RuntimePlanStepsTestCase(
            description="a janitor planned from the synced copy",
            command=["janitor", "--target", "development", "--json", "--no-color"],
            previews="janitor",
            expected_steps=[
                "Loading the synced warehouse state",
                "Discovering the project",
                "Compiling the project",
                "Reading warehouse state",
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_plan_request_when_the_location_runtime_plans_it_then_each_step_is_named_in_order_before_the_plan(
    test_case: RuntimePlanStepsTestCase, tmp_path: Path
) -> None:
    project: Path = runtime_plan_project(tmp_path, _PROJECT_FILES, _EMPTY_COPY)
    request: dict[str, object] = {
        "plan": {
            **runtime_plan_shared(project),
            **runtime_plan_member(project, test_case.command),
            "previews": test_case.previews,
        }
    }
    progress, reply, stderr = runtime_plan_replies(project, request)

    assert [line["step"] for line in progress] == test_case.expected_steps, stderr
    assert reply["exit_code"] == 0, stderr


@pytest.mark.parametrize(
    "test_case",
    [
        RuntimePlanStopTestCase(
            description="a build",
            command=["plan", "--target", "development", "--json", "--no-color"],
            previews="build",
            expected_steps=[],
            expected_message="The plan stopped: its server stopped waiting for it",
        ),
        RuntimePlanStopTestCase(
            description="a clone",
            command=["clone", "--to", "development", "--from", "production", "--no-color"],
            previews="clone",
            expected_steps=[],
            expected_message="The plan stopped: its server stopped waiting for it",
        ),
        RuntimePlanStopTestCase(
            description="a janitor",
            command=["janitor", "--target", "development", "--json", "--no-color"],
            previews="janitor",
            expected_steps=[],
            expected_message="The plan stopped: its server stopped waiting for it",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_plan_whose_server_stopped_waiting_when_the_location_runtime_plans_it_then_it_runs_no_step_and_replies_stopped(
    test_case: RuntimePlanStopTestCase, tmp_path: Path
) -> None:
    project: Path = runtime_plan_project(tmp_path, _PROJECT_FILES, _EMPTY_COPY)
    request: dict[str, object] = {
        "plan": {
            **runtime_plan_shared(project),
            **runtime_plan_member(project, test_case.command),
            "previews": test_case.previews,
            "stop_marker": str(tmp_path / "stopped"),
        }
    }
    progress, reply, stderr = runtime_plan_replies(project, request)

    assert (progress, reply["failed"]["message"]) == (
        test_case.expected_steps,
        test_case.expected_message,
    ), stderr


@pytest.mark.parametrize(
    "test_case",
    [
        RuntimeGroupStopTestCase(
            description="two members, each a build",
            jobs=["orders_job", "refunds_job"],
            expected_progress=[],
            expected_reply={"members": []},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_whose_server_stopped_waiting_when_the_location_runtime_plans_it_then_it_starts_no_member(
    test_case: RuntimeGroupStopTestCase, tmp_path: Path
) -> None:
    project: Path = runtime_plan_project(tmp_path, _PROJECT_FILES, _EMPTY_COPY)
    build: list[str] = ["plan", "--target", "development", "--json", "--no-color"]
    request: dict[str, object] = {
        "group_plan": {
            **runtime_plan_shared(project),
            "stop_marker": str(tmp_path / "stopped"),
            "members": [
                {"job": job, **runtime_plan_member(project, build)} for job in test_case.jobs
            ],
        }
    }
    progress, reply, stderr = runtime_plan_replies(project, request)

    assert (progress, reply) == (test_case.expected_progress, test_case.expected_reply), stderr


@pytest.mark.parametrize(
    "test_case",
    [
        RuntimeGroupCompileTestCase(
            description="one member",
            jobs=["orders_job"],
            expected_progress=[
                {"member": 1, "of": 1, "job": "orders_job"},
                {"step": "Loading the synced warehouse state"},
                *_HELD_STEPS,
            ],
        ),
        RuntimeGroupCompileTestCase(
            description="two members, the second reusing the first's synced state",
            jobs=["orders_job", "refunds_job"],
            expected_progress=[
                {"member": 1, "of": 2, "job": "orders_job"},
                {"step": "Loading the synced warehouse state"},
                *_HELD_STEPS,
                {"member": 2, "of": 2, "job": "refunds_job"},
                *_HELD_STEPS,
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_in_a_runtime_holding_no_project_when_it_plans_then_it_compiles_once_and_each_member_plans_as_it_would_alone(
    test_case: RuntimeGroupCompileTestCase, tmp_path: Path
) -> None:
    project: Path = runtime_plan_project(tmp_path, _PROJECT_FILES, _EMPTY_COPY)
    build: list[str] = ["plan", "--target", "development", "--json", "--no-color"]
    alone: dict[str, object] = {
        "plan": {**runtime_plan_shared(project), **runtime_plan_member(project, build)}
    }
    # A location sends a group its published version and the sets that version discovered.
    group: dict[str, object] = {
        "group_plan": {
            **runtime_plan_shared(project),
            "generation": 1,
            "discovered": {},
            "members": [
                {"job": job, **runtime_plan_member(project, build)} for job in test_case.jobs
            ],
        }
    }
    _, planned_alone, alone_stderr = runtime_plan_replies(project, alone)
    progress, planned_group, group_stderr = runtime_plan_replies(project, group)
    members: list[tuple[object, dict[str, object]]] = [
        runtime_plan_document(member) for member in planned_group["members"]
    ]

    assert (progress, members) == (
        test_case.expected_progress,
        [runtime_plan_document(planned_alone)] * len(test_case.jobs),
    ), f"{alone_stderr}\n{group_stderr}"


@pytest.mark.parametrize(
    "test_case",
    [
        RuntimeRefusedPlanTestCase(
            description="one plan",
            kind="plan",
            jobs=[],
            expected_reply=(None, _REFUSED),
        ),
        RuntimeRefusedPlanTestCase(
            description="a group of two",
            kind="group_plan",
            jobs=["orders_job", "refunds_job"],
            expected_reply=([], _REFUSED),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_plan_on_a_version_the_runtime_never_compiled_and_without_its_sets_when_it_plans_then_it_replies_the_refusal(
    test_case: RuntimeRefusedPlanTestCase, tmp_path: Path
) -> None:
    project: Path = runtime_plan_project(tmp_path, _PROJECT_FILES, _EMPTY_COPY)
    build: list[str] = ["plan", "--target", "development", "--json", "--no-color"]
    shared: dict[str, object] = {**runtime_plan_shared(project), "generation": 7}
    member: dict[str, object] = runtime_plan_member(project, build)
    planned: dict[str, dict[str, object]] = {
        "plan": {**shared, **member},
        "group_plan": {**shared, "members": [{"job": job, **member} for job in test_case.jobs]},
    }
    _, reply, stderr = runtime_plan_replies(project, {test_case.kind: planned[test_case.kind]})

    assert (reply.get("members"), reply.get("failed", {}).get("message")) == (
        test_case.expected_reply
    ), stderr


@pytest.mark.parametrize(
    "test_case",
    [
        RuntimeGroupFreshnessTestCase(
            description="three members, each checking both sources",
            jobs=["orders_job", "refunds_job", "returns_job"],
            expected_lines=[
                "Source freshness  6 checks of 2 sources for 3 group members, 6 unknown"
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_group_whose_members_check_source_freshness_when_the_runtime_plans_it_then_it_logs_one_line_for_the_group(
    test_case: RuntimeGroupFreshnessTestCase, tmp_path: Path
) -> None:
    project: Path = runtime_plan_project(tmp_path, _FRESHNESS_FILES, _EMPTY_COPY)
    build: list[str] = ["plan", "--target", "development", "--json", "--no-color"]
    group: dict[str, object] = {
        "group_plan": {
            **runtime_plan_shared(project),
            "generation": 1,
            "discovered": {},
            "members": [
                {"job": job, **runtime_plan_member(project, build)} for job in test_case.jobs
            ],
        }
    }
    _, reply, stderr = runtime_plan_replies(project, group)
    lines: list[str] = re.findall(r"^.*reshness.*$", stderr, flags=re.MULTILINE)

    assert (len(reply["members"]), lines) == (len(test_case.jobs), test_case.expected_lines), stderr


@pytest.mark.parametrize(
    "test_case",
    [
        RuntimeJanitorCopyTestCase(
            description="before every state table first syncs, one the copy doesn't list may still hold history",
            synced_at=None,
            expected_unknowns=[
                f"whether main.{table} has history to prune" for table in _STATE_TABLES
            ],
        ),
        RuntimeJanitorCopyTestCase(
            description="once every state table has synced, one the copy doesn't list doesn't exist",
            synced_at="2026-11-02T08:00:00Z",
            expected_unknowns=[],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_janitor_planned_from_the_copy_when_a_state_table_is_not_listed_then_it_is_unknown_only_before_the_first_full_sync(
    test_case: RuntimeJanitorCopyTestCase, tmp_path: Path
) -> None:
    project: Path = runtime_plan_project(
        tmp_path, _PROJECT_FILES, {**_EMPTY_COPY, "synced_at": test_case.synced_at}
    )
    request: dict[str, object] = {
        "plan": {
            **runtime_plan_shared(project),
            **runtime_plan_member(
                project, ["janitor", "--target", "development", "--json", "--no-color"]
            ),
            "previews": "janitor",
        }
    }
    _, reply, stderr = runtime_plan_replies(project, request)
    document: dict[str, Any] = json.loads(reply["output"])

    assert document["synced_copy"]["unknown_until_run"] == test_case.expected_unknowns, stderr
    assert document["nodes"] == [], stderr
