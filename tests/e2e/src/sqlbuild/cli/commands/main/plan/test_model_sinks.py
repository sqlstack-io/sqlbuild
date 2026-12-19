"""E2E coverage for model sinks in `sqb plan`: which sinks a selection plans, and what each will do on the target."""

from __future__ import annotations

import json
import re
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.plan._test_types import (
    ModelSinkPlanE2ETestCase,
    ModelSinkPlanJsonE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.plan.helpers import MODEL_SINKS_FILES
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_BUILD_ORDERS: tuple[str, ...] = ("build", "--select", "orders")
_UNCHANGED_MODEL: str = r"unchanged model"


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
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="model_sinks", repo_files=MODEL_SINKS_FILES
    )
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
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="model_sinks", repo_files=MODEL_SINKS_FILES
    )
    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *_BUILD_ORDERS), project_dir=project_dir
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", "--json", *test_case.plan_args), project_dir=project_dir
    )

    assert built.returncode == 0, built.stdout + built.stderr
    assert result.returncode == 0, result.stdout + result.stderr
    assert json.loads(result.stdout).get("sinks") == test_case.expected_sinks, result.stdout
