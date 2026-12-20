"""Integration coverage for when a model's sink runs in `sqb build`, and what its result says."""

from __future__ import annotations

import json
import re
from pathlib import Path
from typing import Any

import pytest

from sqlbuild._native import run_cli
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    SinkBuildJsonTestCase,
    SinkBuildTestCase,
    SinkIntegrationTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    SINK_AUDITED_RAW_ORDERS_SQL,
    SINK_BROKEN_ORDERS_SQL,
    SINK_BROKEN_OTHER_SQL,
    SINK_BROKEN_RAW_ORDERS_SQL,
    SINK_BUILD_PROJECT_TOML,
    SINK_DISABLED_ORDERS_SQL,
    SINK_INCREMENTAL_ORDERS_SQL,
    SINK_ORDERS_SQL,
    SINK_READING_ORDERS_SQL,
    hide_relation_from_planning,
    run_build,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files

_SINK_ROW: str = r"sink\s+orders\.serving\s+"
_SKIPPED_SINK: str = _SINK_ROW + r"SKIP\s+[\d.]+s\s+"
_NOT_DELIVERED: str = "delivery not available yet"
_STOPPED: str = "--fail-fast stopped the build"
_DEGRADED: str = "integration output degraded"


@pytest.mark.parametrize(
    "test_case",
    [
        SinkBuildTestCase(
            description="a built model's sink would deliver",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            setup_argv=(),
            hidden_relations=(),
            argv=("--select", "orders"),
            expected_exit_code=0,
            expected_patterns=(rf"{_SKIPPED_SINK}{_NOT_DELIVERED}",),
        ),
        SinkBuildTestCase(
            description="a model N006 leaves unbuilt skips its sink, naming the model and why",
            models={"sql/models/orders.sql": SINK_INCREMENTAL_ORDERS_SQL},
            setup_argv=(("--select", "orders"),),
            hidden_relations=("orders",),
            argv=("--select", "orders"),
            expected_exit_code=1,
            expected_patterns=(
                rf"{_SKIPPED_SINK}skipped: orders wasn't built \(failed with N006\)",
            ),
        ),
        SinkBuildTestCase(
            description="an upstream failure skips the sink with that cause",
            models={
                "sql/models/raw_orders.sql": SINK_BROKEN_RAW_ORDERS_SQL,
                "sql/models/orders.sql": SINK_READING_ORDERS_SQL,
            },
            setup_argv=(),
            hidden_relations=(),
            argv=(),
            expected_exit_code=1,
            expected_patterns=(
                rf"{_SKIPPED_SINK}skipped: orders wasn't built \(upstream raw_orders failed\)",
            ),
        ),
        SinkBuildTestCase(
            description="a failing error audit upstream skips the sink with that cause",
            models={
                "sql/models/raw_orders.sql": SINK_AUDITED_RAW_ORDERS_SQL,
                "sql/models/orders.sql": SINK_READING_ORDERS_SQL,
            },
            setup_argv=(),
            hidden_relations=(),
            argv=(),
            expected_exit_code=1,
            expected_patterns=(
                rf"{_SKIPPED_SINK}skipped: orders wasn't built \(upstream raw_orders failed\)",
            ),
        ),
        SinkBuildTestCase(
            description="a sink selected alone would deliver the existing table, building nothing",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            setup_argv=(("--select", "orders"),),
            hidden_relations=(),
            argv=("--select", "sink:orders.serving"),
            expected_exit_code=0,
            expected_patterns=(rf"{_SKIPPED_SINK}{_NOT_DELIVERED}", r"TOTAL=1\b"),
        ),
        SinkBuildTestCase(
            description="a sink selected itself whose model fails in the run is refused with N014",
            models={"sql/models/orders.sql": SINK_BROKEN_ORDERS_SQL},
            setup_argv=(),
            hidden_relations=(),
            argv=("--select", "+sink:orders.serving"),
            expected_exit_code=1,
            expected_patterns=(
                rf"{_SINK_ROW}FAIL",
                r"\[N014\] sink orders\.serving was selected, but orders wasn't built \(failed",
            ),
        ),
        SinkBuildTestCase(
            description="a sink a selected job names whose model fails is refused with N014",
            models={
                "sql/models/orders.sql": SINK_BROKEN_ORDERS_SQL,
                "orchestration/jobs/nightly_job.toml": (
                    'name = "nightly_job"\ndescription = "Orders and their sink."\n'
                    'select = "+sink:orders.serving"\n'
                ),
            },
            setup_argv=(),
            hidden_relations=(),
            argv=("--select", "job:nightly_job"),
            expected_exit_code=1,
            expected_patterns=(
                rf"{_SINK_ROW}FAIL",
                r"\[N014\] sink orders\.serving was selected, but orders wasn't built \(failed",
            ),
        ),
        SinkBuildTestCase(
            description="a sink glob selected with its upstream whose model fails is refused",
            models={"sql/models/orders.sql": SINK_BROKEN_ORDERS_SQL},
            setup_argv=(),
            hidden_relations=(),
            argv=("--select", "+sink:orders.*"),
            expected_exit_code=1,
            expected_patterns=(
                r"\[N014\] sink orders\.serving was selected, but orders wasn't built",
            ),
        ),
        SinkBuildTestCase(
            description="every sink selected by kind with its upstream whose model fails is refused",
            models={"sql/models/orders.sql": SINK_BROKEN_ORDERS_SQL},
            setup_argv=(),
            hidden_relations=(),
            argv=("--select", "+kind:sink"),
            expected_exit_code=1,
            expected_patterns=(
                r"\[N014\] sink orders\.serving was selected, but orders wasn't built",
            ),
        ),
        SinkBuildTestCase(
            description="a sink selected itself whose model is disabled is skipped, not refused",
            models={"sql/models/orders.sql": SINK_DISABLED_ORDERS_SQL},
            setup_argv=(),
            hidden_relations=(),
            argv=("--select", "+sink:orders.serving"),
            expected_exit_code=0,
            expected_patterns=(rf"{_SKIPPED_SINK}skipped: orders wasn't built \(disabled\)",),
        ),
        SinkBuildTestCase(
            # The --fail-fast cases rely on serial, name-ordered scheduling.
            description="a sink selected itself whose model a stop held back is skipped, not refused",
            models={
                "sql/models/orders.sql": SINK_ORDERS_SQL,
                "sql/models/aa_broken.sql": SINK_BROKEN_OTHER_SQL,
            },
            setup_argv=(),
            hidden_relations=(),
            argv=(
                "--concurrency",
                "1",
                "--fail-fast",
                "--select",
                "aa_broken +sink:orders.serving",
            ),
            expected_exit_code=1,
            expected_patterns=(rf"{_SKIPPED_SINK}skipped: orders wasn't built \({_STOPPED}\)",),
        ),
        SinkBuildTestCase(
            description="a sink a stop leaves after its model built says the build stopped",
            models={
                "sql/models/orders.sql": SINK_ORDERS_SQL,
                "sql/models/zz_broken.sql": SINK_BROKEN_OTHER_SQL,
            },
            setup_argv=(),
            hidden_relations=(),
            argv=("--concurrency", "1", "--fail-fast", "--select", "orders zz_broken"),
            expected_exit_code=1,
            expected_patterns=(rf"{_SKIPPED_SINK}{_STOPPED}\n",),
        ),
        SinkBuildTestCase(
            description="a sink selected alone in a stopped build says the build stopped",
            models={
                "sql/models/orders.sql": SINK_ORDERS_SQL,
                "sql/models/aa_broken.sql": SINK_BROKEN_OTHER_SQL,
            },
            setup_argv=(("--select", "orders"),),
            hidden_relations=(),
            argv=("--concurrency", "1", "--fail-fast", "--select", "aa_broken sink:orders.serving"),
            expected_exit_code=1,
            expected_patterns=(rf"{_SKIPPED_SINK}{_STOPPED}\n",),
        ),
        SinkBuildTestCase(
            description="a sink its target switches off says so",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            setup_argv=(),
            hidden_relations=(),
            argv=("--target", "ci", "--select", "orders"),
            expected_exit_code=0,
            expected_patterns=(rf"{_SKIPPED_SINK}disabled on ci",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_sink_when_building_then_it_runs_only_after_its_model_is_built_or_when_selected(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
    test_case: SinkBuildTestCase,
) -> None:
    write_files(
        project_dir=tmp_path,
        files={"sqlbuild_project.toml": SINK_BUILD_PROJECT_TOML, **test_case.models},
    )
    setup: list[tuple[int, str]] = [
        run_build(project_dir=tmp_path, flags=argv, capsys=capsys) for argv in test_case.setup_argv
    ]
    for name in test_case.hidden_relations:
        hide_relation_from_planning(monkeypatch=monkeypatch, name=name)

    exit_code, output = run_build(project_dir=tmp_path, flags=test_case.argv, capsys=capsys)

    assert [code for code, _ in setup] == [0] * len(setup), setup
    assert exit_code == test_case.expected_exit_code, output
    assert {
        pattern: re.search(pattern, output) is not None for pattern in test_case.expected_patterns
    } == dict.fromkeys(test_case.expected_patterns, True), output


@pytest.mark.parametrize(
    "test_case",
    [
        SinkBuildJsonTestCase(
            description="a built model's sink is skipped as not delivered, and a refused one fails",
            models={
                "sql/models/orders.sql": SINK_ORDERS_SQL,
                "sql/models/customers.sql": SINK_BROKEN_ORDERS_SQL,
            },
            argv=("--select", "orders +sink:customers.serving"),
            expected_sinks={
                "orders.serving": ("sink", "skipped", _NOT_DELIVERED, None),
                "customers.serving": ("sink", "failed", None, "N014"),
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_model_sinks_when_building_json_then_each_sink_is_an_asset_with_its_outcome(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], test_case: SinkBuildJsonTestCase
) -> None:
    write_files(
        project_dir=tmp_path,
        files={"sqlbuild_project.toml": SINK_BUILD_PROJECT_TOML, **test_case.models},
    )
    _ = capsys.readouterr()

    exit_code: int = run_cli(
        ["--project-dir", str(tmp_path), "--no-color", "build", "--json", *test_case.argv]
    )
    payload: dict[str, Any] = json.loads(capsys.readouterr().out)
    assets: dict[str, tuple[object, ...]] = {
        asset["name"]: (
            asset["kind"],
            asset["status"],
            asset.get("skip_reason"),
            asset.get("error_code"),
        )
        for asset in payload["assets"]
    }

    assert exit_code == 1, payload
    assert {name: assets.get(name) for name in test_case.expected_sinks} == (
        test_case.expected_sinks
    ), payload


@pytest.mark.parametrize(
    "test_case",
    [
        SinkIntegrationTestCase(
            description="a sink is left out of integration results, and its model stays in them",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            argv=("--select", "orders"),
            expected_resource_ids=("model:orders",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_sink_when_building_with_integration_results_then_output_is_not_degraded(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
    test_case: SinkIntegrationTestCase,
) -> None:
    write_files(
        project_dir=tmp_path,
        files={"sqlbuild_project.toml": SINK_BUILD_PROJECT_TOML, **test_case.models},
    )
    records_path: Path = tmp_path / "integration.jsonl"
    monkeypatch.setenv("SQLBUILD_INTEGRATION_RESULT_PATH", str(records_path))

    exit_code, output = run_build(project_dir=tmp_path, flags=test_case.argv, capsys=capsys)
    resource_ids: tuple[str, ...] = tuple(
        json.loads(line)["resource_id"]
        for line in records_path.read_text(encoding="utf-8").splitlines()
    )

    assert (exit_code, _DEGRADED in output) == (0, False), output
    assert resource_ids == test_case.expected_resource_ids, output
