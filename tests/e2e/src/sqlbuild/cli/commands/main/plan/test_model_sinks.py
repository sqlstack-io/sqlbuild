"""E2E coverage for model sinks in `sqb plan`: which sinks a selection plans, and what each will do on the target."""

from __future__ import annotations

import json
import re
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.plan._test_types import (
    ModelSinkCommandE2ETestCase,
    ModelSinkPlanE2ETestCase,
    ModelSinkPlanJsonE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.plan.helpers import model_sinks_project
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb

_BUILD_ORDERS: tuple[str, ...] = ("build", "--select", "orders")
_UNCHANGED_MODEL: str = r"unchanged model"
_PLANNED_SUMMARY_SQL: str = (
    "SELECT json_extract(payload, '$.name') FROM recall_events "
    "WHERE event_type = 'invocation_phase' AND json_extract(payload, '$.phase') = 'planned' "
    "ORDER BY occurred_at DESC LIMIT 1"
)
_ORDERS_FILE: str = "sql/models/orders.sql"
_DISABLED_ORDERS: tuple[tuple[str, str, str], ...] = (
    (_ORDERS_FILE, "materialized table,", "materialized table,\n  enabled false,"),
)


@pytest.mark.parametrize(
    "test_case",
    [
        ModelSinkPlanE2ETestCase(
            description="a selected model plans its sinks",
            setup_commands=(),
            plan_args=("--select", "orders"),
            expected_patterns=(
                r"Sinks \(2\)",
                r"orders\s+sink serving\n",
                r"orders\s+sink crm\n",
                r"2 sinks to deliver",
            ),
            unexpected_patterns=(_UNCHANGED_MODEL,),
        ),
        ModelSinkPlanE2ETestCase(
            description="a sink selected alone delivers from the model's existing table",
            setup_commands=(_BUILD_ORDERS,),
            plan_args=("--select", "sink:orders.serving"),
            expected_patterns=(
                r"Sinks \(1\)",
                r"orders\s+sink serving · from the existing table",
                r"Plan complete\s+1 sink to deliver\n",
            ),
            unexpected_patterns=(r"sink crm", r"\d+ selected", _UNCHANGED_MODEL),
        ),
        ModelSinkPlanE2ETestCase(
            description="an excluded model takes its sinks with it",
            setup_commands=(),
            plan_args=("--select", "kind:sink customers", "--exclude", "orders"),
            expected_patterns=(r"customers",),
            unexpected_patterns=(r"Sinks \(", r"sink serving", r"sink crm"),
        ),
        ModelSinkPlanE2ETestCase(
            description="a sink the target switches off and one narrowed to prod deliver nothing on ci",
            setup_commands=(),
            plan_args=("--target", "ci", "--select", "orders"),
            expected_patterns=(
                r"orders\s+sink serving · disabled on ci",
                r"orders\s+sink crm · not on this target \(only prod\)",
            ),
            unexpected_patterns=(r"sinks? to deliver", _UNCHANGED_MODEL),
        ),
        ModelSinkPlanE2ETestCase(
            description="sinks selected alone that are off on ci don't need their model's table",
            setup_commands=(),
            plan_args=("--target", "ci", "--select", "kind:sink"),
            expected_patterns=(
                r"orders\s+sink serving · disabled on ci",
                r"orders\s+sink crm · not on this target \(only prod\)",
            ),
            unexpected_patterns=(r"sinks? to deliver", r"S301"),
        ),
        ModelSinkPlanE2ETestCase(
            description="the project's default target decides which sinks deliver",
            setup_commands=(),
            plan_args=("--select", "orders"),
            expected_patterns=(
                r"orders\s+sink serving · disabled on ci",
                r"orders\s+sink crm · not on this target \(only prod\)",
            ),
            unexpected_patterns=(r"sinks? to deliver",),
            file_edits=(
                ("sqlbuild_project.toml", 'default_target = "prod"', 'default_target = "ci"'),
            ),
        ),
        ModelSinkPlanE2ETestCase(
            description="a selected model the plan skips delivers none of its sinks",
            setup_commands=(),
            plan_args=("--select", "orders"),
            expected_patterns=(
                r"orders\s+sink serving · skipped: orders wasn't built \(disabled\)\n",
                r"orders\s+sink crm · skipped: orders wasn't built \(disabled\)\n",
            ),
            unexpected_patterns=(r"sinks? to deliver", r"from the existing table"),
            file_edits=_DISABLED_ORDERS,
        ),
        ModelSinkPlanE2ETestCase(
            description="a full refresh reloads a sink, and full_refresh false keeps the other's write",
            setup_commands=(_BUILD_ORDERS,),
            plan_args=("--select", "orders", "--full-refresh"),
            expected_patterns=(
                r"orders\s+sink serving · reload \(full refresh\)",
                r"orders\s+sink crm · not reloaded \(full_refresh false\)",
            ),
            unexpected_patterns=(_UNCHANGED_MODEL,),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_model_sinks_when_planning_then_each_planned_sink_says_what_it_will_do(
    tmp_path: Path, test_case: ModelSinkPlanE2ETestCase
) -> None:
    project_dir: Path = model_sinks_project(tmp_path, test_case.file_edits)
    setup: list[subprocess.CompletedProcess[str]] = [
        run_sqb(command=("--no-color", *command), project_dir=project_dir)
        for command in test_case.setup_commands
    ]

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", *test_case.plan_args), project_dir=project_dir
    )

    assert [run.returncode for run in setup] == [0] * len(setup), [run.stdout for run in setup]
    assert result.returncode == 0, result.stdout + result.stderr
    assert {
        pattern: re.search(pattern, result.stdout) is not None
        for pattern in test_case.expected_patterns
    } == dict.fromkeys(test_case.expected_patterns, True), result.stdout
    assert {
        pattern: re.search(pattern, result.stdout) is not None
        for pattern in test_case.unexpected_patterns
    } == dict.fromkeys(test_case.unexpected_patterns, False), result.stdout


@pytest.mark.parametrize(
    "test_case",
    [
        ModelSinkPlanJsonE2ETestCase(
            description="each sink's action, and whether it reloads, on a full refresh",
            plan_args=("--select", "orders", "--full-refresh"),
            expected_sinks=[
                {
                    "name": "orders.serving",
                    "model": "orders",
                    "sink": "serving",
                    "action": "reload",
                    "reload": True,
                    "full_refresh": True,
                },
                {
                    "name": "orders.crm",
                    "model": "orders",
                    "sink": "crm",
                    "action": "no_reload",
                    "reload": False,
                    "full_refresh": False,
                },
            ],
        ),
        ModelSinkPlanJsonE2ETestCase(
            description="the sinks of a selected model the plan skips are skipped, with why",
            plan_args=("--select", "orders"),
            expected_sinks=[
                {
                    "name": "orders.serving",
                    "model": "orders",
                    "sink": "serving",
                    "action": "skipped",
                    "reload": False,
                    "full_refresh": True,
                    "reason": "skipped: orders wasn't built (disabled)",
                },
                {
                    "name": "orders.crm",
                    "model": "orders",
                    "sink": "crm",
                    "action": "skipped",
                    "reload": False,
                    "full_refresh": False,
                    "reason": "skipped: orders wasn't built (disabled)",
                },
            ],
            file_edits=_DISABLED_ORDERS,
        ),
        ModelSinkPlanJsonE2ETestCase(
            description="a disabled sink and an off-target sink say why they don't deliver",
            plan_args=("--target", "ci", "--select", "orders"),
            expected_sinks=[
                {
                    "name": "orders.serving",
                    "model": "orders",
                    "sink": "serving",
                    "action": "disabled",
                    "reload": False,
                    "full_refresh": True,
                    "reason": "disabled on ci",
                },
                {
                    "name": "orders.crm",
                    "model": "orders",
                    "sink": "crm",
                    "action": "not_on_target",
                    "reload": False,
                    "full_refresh": False,
                    "reason": "not on this target (only prod)",
                },
            ],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_model_sinks_when_planning_json_then_each_sink_has_its_action_and_reload(
    tmp_path: Path, test_case: ModelSinkPlanJsonE2ETestCase
) -> None:
    project_dir: Path = model_sinks_project(tmp_path, test_case.file_edits)
    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *_BUILD_ORDERS), project_dir=project_dir
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", "--json", *test_case.plan_args), project_dir=project_dir
    )

    assert built.returncode == 0, built.stdout + built.stderr
    assert result.returncode == 0, result.stdout + result.stderr
    assert json.loads(result.stdout).get("sinks") == test_case.expected_sinks, result.stdout


@pytest.mark.parametrize(
    "test_case",
    [
        ModelSinkCommandE2ETestCase(
            description="a sink selected alone without its model's table needs the model selected",
            setup_commands=(),
            command=("plan", "--select", "sink:orders.serving"),
            expected_exit_code=1,
            expected_fragments=("error[S301]", "add + before your selection"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_model_sinks_when_planning_without_their_tables_then_the_plan_fails(
    tmp_path: Path, test_case: ModelSinkCommandE2ETestCase
) -> None:
    project_dir: Path = model_sinks_project(tmp_path, ())
    setup: list[subprocess.CompletedProcess[str]] = [
        run_sqb(command=("--no-color", *command), project_dir=project_dir)
        for command in test_case.setup_commands
    ]

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project_dir
    )

    output: str = result.stdout + result.stderr
    assert [run.returncode for run in setup] == [0] * len(setup), [run.stdout for run in setup]
    assert result.returncode == test_case.expected_exit_code, output
    assert {
        fragment: fragment in output for fragment in test_case.expected_fragments
    } == dict.fromkeys(test_case.expected_fragments, True), output


@pytest.mark.parametrize(
    "test_case",
    [
        ModelSinkCommandE2ETestCase(
            description="a build of one sink publishes a plan that delivers it",
            setup_commands=(_BUILD_ORDERS,),
            command=("build", "--select", "sink:orders.serving"),
            expected_exit_code=0,
            expected_fragments=("1 sink to deliver",),
        ),
        ModelSinkCommandE2ETestCase(
            description="a build of a model publishes its sinks with its models",
            setup_commands=(),
            command=("build", "--select", "orders"),
            expected_exit_code=0,
            expected_fragments=("1 selected", "2 sinks to deliver"),
        ),
        ModelSinkCommandE2ETestCase(
            description="a build on a target that switches both sinks off publishes no sinks",
            setup_commands=(),
            command=("build", "--target", "ci", "--select", "orders"),
            expected_exit_code=0,
            expected_fragments=("1 selected",),
            unexpected_fragments=("sink",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_model_sinks_when_building_then_the_published_plan_counts_them(
    tmp_path: Path, test_case: ModelSinkCommandE2ETestCase
) -> None:
    project_dir: Path = model_sinks_project(tmp_path, ())
    setup: list[subprocess.CompletedProcess[str]] = [
        run_sqb(command=("--no-color", *command), project_dir=project_dir)
        for command in test_case.setup_commands
    ]
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project_dir
    )

    recall: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "recall", "query", "--json", _PLANNED_SUMMARY_SQL),
        project_dir=project_dir,
    )

    assert [run.returncode for run in setup] == [0] * len(setup), [run.stdout for run in setup]
    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert recall.returncode == 0, recall.stdout + recall.stderr
    [[summary]] = json.loads(recall.stdout)["rows"]
    assert {
        fragment: fragment in summary for fragment in test_case.expected_fragments
    } == dict.fromkeys(test_case.expected_fragments, True), summary
    assert {
        fragment: fragment in summary for fragment in test_case.unexpected_fragments
    } == dict.fromkeys(test_case.unexpected_fragments, False), summary
