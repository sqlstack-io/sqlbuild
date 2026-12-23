"""Integration coverage for when a model's sink runs in `sqb build`, and what its result says."""

from __future__ import annotations

import json
import re
import time
from pathlib import Path
from typing import Any

import duckdb
import pytest
from dagnet.runtime.execution_limits._helpers.running import running_steps

from sqlbuild._native import run_cli, run_sqlload_project
from sqlbuild.executor.loads.main._load_sessions import load_sessions
from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    SinkBuildJsonTestCase,
    SinkBuildTestCase,
    SinkCancelTestCase,
    SinkHistoryTestCase,
    SinkIntegrationTestCase,
    SinkReloadTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    SINK_AUDITED_RAW_ORDERS_SQL,
    SINK_BROKEN_ORDERS_SQL,
    SINK_BROKEN_OTHER_SQL,
    SINK_BROKEN_RAW_ORDERS_SQL,
    SINK_DISABLED_ORDERS_SQL,
    SINK_INCREMENTAL_ORDERS_SQL,
    SINK_KEPT_ORDERS_SQL,
    SINK_ORDERS_SQL,
    SINK_READING_ORDERS_SQL,
    SINK_RECONCILED_FILES,
    SINK_UPSTREAM_AUDITED_FILES,
    hide_relation_from_planning,
    run_build,
    write_sink_project,
)

_SINK_ROW: str = r"sink\s+orders\.serving\s+"
_SKIPPED_SINK: str = _SINK_ROW + r"SKIP\s+[\d.]+s\s+"
_DELIVERED_SINK: str = _SINK_ROW + r"OK\s+[\d.]+s\s+rows=1  to \S+/delivered/orders/orders/"
_STOPPED: str = "--fail-fast stopped the build"
_SINK_DELIVERY: str = "sqlbuild.executor.loads.main._run_sink.run_sqlload_project"
_DEGRADED: str = "integration output degraded"
_SINK_SESSIONS: str = "sqlbuild.executor.build._helpers.load_node.load_sessions"
_DEFERRED_SINK: tuple[str, ...] = (
    "--target",
    "dev",
    "--defer-to",
    "prod",
    "--select",
    "sink:orders.serving",
)


@pytest.mark.parametrize(
    "test_case",
    [
        SinkBuildTestCase(
            description="a built model's sink delivers its rows to the destination",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            setup_argv=(),
            hidden_relations=(),
            argv=("--select", "orders"),
            expected_exit_code=0,
            expected_patterns=(_DELIVERED_SINK,),
        ),
        SinkBuildTestCase(
            description="a delivery SQLLoad refuses fails with SQLLoad's error and its code",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            setup_argv=(),
            hidden_relations=(),
            argv=("--select", "orders"),
            expected_exit_code=1,
            expected_patterns=(
                rf"{_SINK_ROW}FAIL\s+[\d.]+s\n",
                r"error\s+\[N001\] cannot open\s",
            ),
            root="blocked",
        ),
        SinkBuildTestCase(
            description="a failing end-of-build error audit on the model holds its sink back",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL, **SINK_RECONCILED_FILES},
            setup_argv=(),
            hidden_relations=(),
            argv=(),
            expected_exit_code=1,
            expected_patterns=(rf"{_SKIPPED_SINK}audit orders_match failed\n",),
        ),
        SinkBuildTestCase(
            description="an error audit on an upstream model holds the model it feeds and its sink",
            models=SINK_UPSTREAM_AUDITED_FILES,
            setup_argv=(),
            hidden_relations=(),
            argv=(),
            expected_exit_code=1,
            expected_patterns=(
                r"table\s+orders\s+SKIP\s+audit raw_orders_coded failed\n",
                rf"{_SKIPPED_SINK}skipped: orders wasn't built \(audit raw_orders_coded failed\)",
            ),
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
            description="a sink selected alone delivers the existing table, building nothing",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            setup_argv=(("--select", "orders"),),
            hidden_relations=(),
            argv=("--select", "sink:orders.serving"),
            expected_exit_code=0,
            expected_patterns=(_DELIVERED_SINK, r"TOTAL=1\b"),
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
    write_sink_project(project_dir=tmp_path, models=test_case.models, root=test_case.root)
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
        SinkBuildTestCase(
            description="a deferring build delivers the model's table on its own target",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            setup_argv=(("--select", "orders"), ("--target", "dev", "--select", "orders")),
            hidden_relations=(),
            argv=_DEFERRED_SINK,
            expected_exit_code=0,
            expected_patterns=(_DELIVERED_SINK,),
        ),
        SinkBuildTestCase(
            description="a deferring build refuses a sink whose model has no table on its target",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            setup_argv=(("--select", "orders"),),
            hidden_relations=(),
            argv=_DEFERRED_SINK,
            expected_exit_code=1,
            expected_patterns=(
                r"error\[S301\]: 1 upstream model this build reads doesn't exist in target 'dev'",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_deferring_build_when_a_sink_is_selected_alone_then_it_never_reads_the_deferred_table(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], test_case: SinkBuildTestCase
) -> None:
    write_sink_project(project_dir=tmp_path, models=test_case.models, root=test_case.root)
    setup: list[tuple[int, str]] = [
        run_build(project_dir=tmp_path, flags=argv, capsys=capsys) for argv in test_case.setup_argv
    ]
    with duckdb.connect(str(tmp_path / "shop.duckdb")) as warehouse:
        warehouse.execute("INSERT INTO prod.orders VALUES (2)")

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
            description="a delivered sink names its destination and rows, and a refused one fails",
            models={
                "sql/models/orders.sql": SINK_ORDERS_SQL,
                "sql/models/customers.sql": SINK_BROKEN_ORDERS_SQL,
            },
            argv=("--select", "orders +sink:customers.serving"),
            expected_sinks={
                "orders.serving": ("sink", "success", None, None, "delivered/orders/orders/", 1),
                "customers.serving": ("sink", "failed", None, "N014", "customers.serving", None),
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_model_sinks_when_building_json_then_each_sink_is_an_asset_with_its_outcome(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], test_case: SinkBuildJsonTestCase
) -> None:
    write_sink_project(project_dir=tmp_path, models=test_case.models, root="delivered")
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
            str(asset.get("target")).removeprefix(f"{tmp_path}/"),
            asset.get("rows_loaded"),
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
    write_sink_project(project_dir=tmp_path, models=test_case.models, root="delivered")
    records_path: Path = tmp_path / "integration.jsonl"
    monkeypatch.setenv("SQLBUILD_INTEGRATION_RESULT_PATH", str(records_path))

    exit_code, output = run_build(project_dir=tmp_path, flags=test_case.argv, capsys=capsys)
    resource_ids: tuple[str, ...] = tuple(
        json.loads(line)["resource_id"]
        for line in records_path.read_text(encoding="utf-8").splitlines()
    )

    assert (exit_code, _DEGRADED in output) == (0, False), output
    assert resource_ids == test_case.expected_resource_ids, output


@pytest.mark.parametrize(
    "test_case",
    [
        SinkReloadTestCase(
            description="a model's full refresh reloads its sink",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            argv=("--full-refresh", "--select", "orders"),
            expected_reloads=(True,),
        ),
        SinkReloadTestCase(
            description="a model's full refresh keeps the normal write of a full_refresh false sink",
            models={"sql/models/orders.sql": SINK_KEPT_ORDERS_SQL},
            argv=("--full-refresh", "--select", "orders"),
            expected_reloads=(False,),
        ),
        SinkReloadTestCase(
            description="an ordinary build never reloads a sink",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            argv=("--select", "orders"),
            expected_reloads=(False,),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_full_refresh_when_delivering_its_sink_then_only_sinks_taking_it_reload(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
    test_case: SinkReloadTestCase,
) -> None:
    write_sink_project(project_dir=tmp_path, models=test_case.models, root="delivered")
    reloads: list[bool] = []
    stages: list[object] = []

    def heard(**kwargs: Any) -> str:
        reloads.append(kwargs["plan"][2][0][0])
        return run_sqlload_project(**kwargs)

    def opened(**kwargs: Any) -> dict[str, dict[str, object]]:
        stages.append(kwargs.get("stages"))
        return load_sessions(**kwargs)

    monkeypatch.setattr(_SINK_DELIVERY, heard)
    monkeypatch.setattr(_SINK_SESSIONS, opened)

    exit_code, output = run_build(project_dir=tmp_path, flags=test_case.argv, capsys=capsys)

    assert (exit_code, re.search(_DELIVERED_SINK, output) is not None) == (0, True), output
    assert tuple(reloads) == test_case.expected_reloads, output
    assert stages == [False], output


@pytest.mark.parametrize(
    "test_case",
    [
        SinkCancelTestCase(
            description="a full refresh cancelled as it starts leaves the destination as it was",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            argv=("--full-refresh", "--select", "orders"),
            expected_fragment="cancelled after 0 rows",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_delivered_sink_when_the_build_is_cancelled_as_it_delivers_then_it_stops_unchanged(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
    test_case: SinkCancelTestCase,
) -> None:
    write_sink_project(project_dir=tmp_path, models=test_case.models, root="delivered")
    first_code, first_output = run_build(
        project_dir=tmp_path, flags=("--select", "orders"), capsys=capsys
    )
    delivered: Path = tmp_path / "delivered" / "orders" / "orders"
    before: dict[str, bytes] = {path.name: path.read_bytes() for path in delivered.glob("[!_]*")}

    def cancelled(**kwargs: Any) -> str:
        running_steps.cancel()
        deadline: float = time.monotonic() + 5
        while not kwargs["hooks"][2].cancelled and time.monotonic() < deadline:
            time.sleep(0.01)
        return run_sqlload_project(**kwargs)

    monkeypatch.setattr(_SINK_DELIVERY, cancelled)

    exit_code, output = run_build(project_dir=tmp_path, flags=test_case.argv, capsys=capsys)
    after: dict[str, bytes] = {path.name: path.read_bytes() for path in delivered.glob("[!_]*")}

    assert first_code == 0, first_output
    assert (exit_code != 0, test_case.expected_fragment in output) == (True, True), output
    assert after == before, output


@pytest.mark.parametrize(
    "test_case",
    [
        SinkHistoryTestCase(
            description="a delivered sink is a node result in run history",
            models={"sql/models/orders.sql": SINK_ORDERS_SQL},
            argv=("--select", "orders"),
            expected_results=[("sink", "orders.serving", "success")],
            expected_rows=[(1,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_delivered_sink_when_building_then_run_history_and_destination_hold_it(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], test_case: SinkHistoryTestCase
) -> None:
    write_sink_project(project_dir=tmp_path, models=test_case.models, root="delivered")

    exit_code, output = run_build(project_dir=tmp_path, flags=test_case.argv, capsys=capsys)
    with duckdb.connect(str(tmp_path / "shop.duckdb")) as warehouse:
        results: list[tuple[str, str, str]] = warehouse.sql(
            "SELECT node_type, node_name, status FROM prod._sqlbuild_node_results "
            "WHERE node_type = 'sink'"
        ).fetchall()
    rows: list[tuple[int]] = duckdb.execute(
        f"SELECT order_id FROM read_parquet('{tmp_path}/delivered/orders/orders/*.parquet')"
    ).fetchall()

    assert exit_code == 0, output
    assert (results, rows) == (test_case.expected_results, test_case.expected_rows), output
