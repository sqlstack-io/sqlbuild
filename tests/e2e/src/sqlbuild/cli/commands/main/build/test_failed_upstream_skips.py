"""Real-CLI coverage that nothing runs downstream of a failure, however the build was selected.

The projects are DuckShop's failed-upstream edge cases.
"""

from __future__ import annotations

import json
import re
from pathlib import Path

import pytest

from sqlbuild._native import CompiledResourceType
from sqlbuild.compiler.python_nodes.types import PythonNodeKind
from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    AssetJoinE2ETestCase,
    EveryKindSkipE2ETestCase,
    FailedUpstreamControlE2ETestCase,
    FailedUpstreamSkipE2ETestCase,
    NodeKindRegistryTestCase,
    ReadSideFailureE2ETestCase,
    RecalledSkipCauseE2ETestCase,
    SoftSkippedLoadAuditE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    FAILED_UPSTREAM_DATABASE,
    FailedUpstreamBuild,
    asset_case_files,
    every_kind_project_files,
    failed_upstream_project_files,
    listed_failed_upstream_selection,
    recalled_skip_causes,
    run_failed_upstream_build,
    run_read_side_build,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import query_duckdb, table_exists

_FETCH_FAILS: tuple[tuple[str, str], ...] = (("FAIL_FETCH", "1"),)
_LOAD_FAILS: tuple[tuple[str, str], ...] = (("FAIL_LOAD", "1"),)
_FETCH_SKIPS: tuple[tuple[str, str], ...] = (("SKIP_FETCH", "1"),)
_FETCH_FAILED: dict[str, str] = {"node_key": "asset:fetch_orders", "kind": "failure"}
_FETCH_SKIPPED: dict[str, str] = {"node_key": "asset:fetch_orders", "kind": "skipped"}
_ALL_CALLS: tuple[str, ...] = (
    "bucket_orders",
    "bucket_totals",
    "clean_orders",
    "fetch_orders",
    "stage_orders",
)
_UNBUILT_RELATIONS_SQL: str = (
    "SELECT table_name FROM information_schema.tables "
    "WHERE table_name IN ('after_model', 'after_loader', 'shop__orders', 'landed_orders') "
    "UNION ALL SELECT function_name FROM duckdb_functions() "
    "WHERE function_name IN ('udf__after_max', 'table_fn__after_ids')"
)


@pytest.mark.parametrize(
    "test_case",
    [
        FailedUpstreamSkipE2ETestCase(
            description="an asset fails before its loader in the whole build",
            round_trip=False,
            env=_FETCH_FAILS,
            selector=(),
            expected_calls=("fetch_orders",),
            expected_reason="upstream fetch_orders failed",
            build_fails=True,
        ),
        FailedUpstreamSkipE2ETestCase(
            description="an asset fails before its loader, listed by name as a job's selection is",
            round_trip=False,
            env=_FETCH_FAILS,
            selector=listed_failed_upstream_selection("bucket_orders"),
            expected_calls=("fetch_orders",),
            expected_reason="upstream fetch_orders failed",
            build_fails=True,
        ),
        FailedUpstreamSkipE2ETestCase(
            description="an asset fails before its loader, listed as a source",
            round_trip=False,
            env=_FETCH_FAILS,
            selector=listed_failed_upstream_selection("source:bucket_orders"),
            expected_calls=("fetch_orders",),
            expected_reason="upstream fetch_orders failed",
            build_fails=True,
        ),
        FailedUpstreamSkipE2ETestCase(
            description="an asset reading SQL fails before its round-trip loader",
            round_trip=True,
            env=_FETCH_FAILS,
            selector=(),
            expected_calls=("fetch_orders",),
            expected_reason="upstream fetch_orders failed",
            build_fails=True,
        ),
        FailedUpstreamSkipE2ETestCase(
            description="an asset reading SQL fails before its round-trip loader, listed as a source",
            round_trip=True,
            env=_FETCH_FAILS,
            selector=listed_failed_upstream_selection("source:bucket_orders"),
            expected_calls=("fetch_orders",),
            expected_reason="upstream fetch_orders failed",
            build_fails=True,
        ),
        FailedUpstreamSkipE2ETestCase(
            description="a loader fails before the loader that depends on it",
            round_trip=False,
            env=_LOAD_FAILS,
            selector=(),
            expected_calls=("bucket_orders", "clean_orders", "fetch_orders", "stage_orders"),
            expected_reason="upstream bucket_orders failed",
            build_fails=True,
        ),
        FailedUpstreamSkipE2ETestCase(
            description="an asset soft-skips on a first run, so its loads keep nothing for the model",
            round_trip=False,
            env=_FETCH_SKIPS,
            selector=(),
            expected_calls=("fetch_orders",),
            expected_reason="upstream bucket_orders was not run",
            build_fails=False,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_failed_upstream_when_building_then_nothing_downstream_of_it_runs(
    tmp_path: Path, test_case: FailedUpstreamSkipE2ETestCase
) -> None:
    build: FailedUpstreamBuild = run_failed_upstream_build(
        tmp_path=tmp_path,
        files=failed_upstream_project_files(round_trip=test_case.round_trip),
        command=("build", "--json", *test_case.selector),
        env=test_case.env,
    )

    output: str = build.result.stdout + build.result.stderr
    assert tuple(sorted(build.calls)) == test_case.expected_calls, test_case.description
    assert (build.result.returncode != 0) == test_case.build_fails, output
    nodes: dict[str, dict[str, object]] = {
        str(node["name"]): node for node in json.loads(build.result.stdout)["assets"]
    }
    assert nodes["orders_from_bucket"]["skip_reason"] == test_case.expected_reason, output
    assert not table_exists(
        db_path=build.project_dir / FAILED_UPSTREAM_DATABASE, table_name="orders_from_bucket"
    ), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        FailedUpstreamControlE2ETestCase(
            description="nothing fails, so every node runs once",
            expected_calls=_ALL_CALLS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_no_failure_when_building_then_every_node_runs_once(
    tmp_path: Path, test_case: FailedUpstreamControlE2ETestCase
) -> None:
    build: FailedUpstreamBuild = run_failed_upstream_build(
        tmp_path=tmp_path,
        files=failed_upstream_project_files(round_trip=False),
        command=("build",),
        env=(),
    )

    assert build.result.returncode == 0, build.result.stdout + build.result.stderr
    assert tuple(sorted(build.calls)) == test_case.expected_calls, test_case.description
    assert table_exists(
        db_path=build.project_dir / FAILED_UPSTREAM_DATABASE, table_name="orders_from_bucket"
    ), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        SoftSkippedLoadAuditE2ETestCase(
            description="a round-trip load soft-skipped on a first run leaves its audit unrun",
            expected_fragments=("reads bucket_orders, which was not built",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_soft_skipped_on_a_first_run_when_building_then_audits_reading_it_skip(
    tmp_path: Path, test_case: SoftSkippedLoadAuditE2ETestCase
) -> None:
    build: FailedUpstreamBuild = run_failed_upstream_build(
        tmp_path=tmp_path,
        files=failed_upstream_project_files(round_trip=True, extra_trees=("audited",)),
        command=("--no-color", "build"),
        env=_FETCH_SKIPS,
    )

    output: str = build.result.stdout + build.result.stderr
    assert build.result.returncode == 0, output
    assert all(fragment in output for fragment in test_case.expected_fragments), output
    assert "does not exist" not in output, output


@pytest.mark.parametrize(
    "test_case",
    [
        RecalledSkipCauseE2ETestCase(
            description="every node below a failed asset names its own upstream and the asset",
            env=_FETCH_FAILS,
            build_fails=True,
            expected_causes={
                "asset:clean_orders": ("asset:fetch_orders", _FETCH_FAILED),
                "asset:stage_orders": ("asset:clean_orders", _FETCH_FAILED),
                "source:bucket_orders": ("asset:stage_orders", _FETCH_FAILED),
                "source:bucket_totals": ("source:bucket_orders", _FETCH_FAILED),
                "model:orders_from_bucket": ("source:bucket_orders", _FETCH_FAILED),
            },
        ),
        RecalledSkipCauseE2ETestCase(
            description="kept nodes name where the soft skip began; a model over the load, the load",
            env=_FETCH_SKIPS,
            build_fails=False,
            expected_causes={
                "asset:stage_orders": ("asset:clean_orders", _FETCH_SKIPPED),
                "source:bucket_orders": ("asset:stage_orders", _FETCH_SKIPPED),
                "model:orders_from_bucket": (
                    "source:bucket_orders",
                    {"node_key": "source:bucket_orders", "kind": "skipped"},
                ),
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_skipped_nodes_when_building_then_recall_names_each_upstream_and_root(
    tmp_path: Path, test_case: RecalledSkipCauseE2ETestCase
) -> None:
    build: FailedUpstreamBuild = run_failed_upstream_build(
        tmp_path=tmp_path,
        files=failed_upstream_project_files(round_trip=False),
        command=("--no-color", "build"),
        env=test_case.env,
    )

    output: str = build.result.stdout + build.result.stderr
    assert (build.result.returncode != 0) == test_case.build_fails, output
    recalled: dict[str, tuple[object, object]] = recalled_skip_causes(project_dir=build.project_dir)
    assert {
        resource_id: recalled.get(resource_id) for resource_id in test_case.expected_causes
    } == test_case.expected_causes, recalled


@pytest.mark.parametrize(
    "test_case",
    [
        NodeKindRegistryTestCase(
            description="each node kind is downstream of a failure in every_kind, or never is",
            expected_downstream={
                "model": "after_model",
                "udf": "udf__after_max",
                "table_fn": "table_fn__after_ids",
                "source": "after_loader",
                "load": "shop",
                "asset": "after_asset",
                "loader": "after_loader",
                "check": "after_check",
            },
            expected_never_downstream={
                "seed": "a seed reads no other node, so nothing upstream of it can fail",
                "sql_test": "a unit test reads its fixtures and gates the model it tests",
                "audit": "an audit runs inside the attempt of what it audits, not as a node",
                "dbt_ref": "a dbt relation is built by dbt; a build never runs it",
                "sql_scenario": "a scenario runs under `sqb test`, never in a build",
                "python": "a build's key for a Python node; its results carry the node's kind",
                "sink": "every_kind declares none; test_model_sink_builds covers its skip",
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_every_node_kind_when_listing_the_guard_then_each_is_downstream_or_never_is(
    test_case: NodeKindRegistryTestCase,
) -> None:
    kinds: set[str] = {kind.value for kind in CompiledResourceType} | {
        kind.value for kind in PythonNodeKind
    }

    assert set(test_case.expected_downstream).isdisjoint(test_case.expected_never_downstream), (
        test_case.description
    )
    assert set(test_case.expected_downstream) | set(test_case.expected_never_downstream) == kinds, (
        test_case.description
    )


@pytest.mark.parametrize(
    "test_case",
    [
        EveryKindSkipE2ETestCase(
            description="a model, functions, a loader, a load, an asset and a check all skip",
            expected_calls=("broken_asset",),
            expected_skipped=(
                ("model", "after_model"),
                ("model", "landed_orders"),
                ("udf", "udf__after_max"),
                ("table_fn", "table_fn__after_ids"),
                ("source", "after_loader"),
                ("asset", "after_asset"),
            ),
            expected_load_line=r"load\s+shop\s+SKIP",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_node_of_every_kind_downstream_of_a_failure_when_building_then_none_runs(
    tmp_path: Path, test_case: EveryKindSkipE2ETestCase
) -> None:
    landing: Path = tmp_path / "landing"
    (landing / "orders").mkdir(parents=True)
    (landing / "orders" / "1.csv").write_text("id,name\n1,first\n", encoding="utf-8")

    build: FailedUpstreamBuild = run_failed_upstream_build(
        tmp_path=tmp_path,
        files=every_kind_project_files(landing=landing),
        command=("build", "--json"),
        env=(),
    )

    output: str = build.result.stdout + build.result.stderr
    assert build.result.returncode != 0, output
    assert build.calls == test_case.expected_calls, test_case.description
    statuses: dict[tuple[str, str], str] = {
        (str(node["kind"]), str(node["name"])): str(node["status"])
        for node in json.loads(build.result.stdout)["assets"]
    }
    assert [statuses[key] for key in test_case.expected_skipped] == ["skipped"] * len(
        test_case.expected_skipped
    ), statuses
    assert "after_check" not in output, test_case.description
    assert re.search(test_case.expected_load_line, build.result.stderr), build.result.stderr
    assert (
        query_duckdb(
            db_path=build.project_dir / FAILED_UPSTREAM_DATABASE, sql=_UNBUILT_RELATIONS_SQL
        )
        == []
    ), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        AssetJoinE2ETestCase(
            description="a failed upstream skips the asset, naming the failure",
            env=(("FIRST_FEED", "fail"),),
            concurrency="1",
            build_fails=True,
            expected_calls=("first_feed", "second_feed"),
            expected_output=r"combined_feed\s+SKIP\s+upstream first_feed failed",
            expected_row=("combined_feed", "skipped", "upstream first_feed failed"),
        ),
        AssetJoinE2ETestCase(
            description="two failed upstreams blame the first failure recorded",
            env=(("FIRST_FEED", "fail"), ("SECOND_FEED", "fail")),
            concurrency="1",
            build_fails=True,
            expected_calls=("first_feed", "second_feed"),
            expected_output=r"combined_feed\s+SKIP\s+upstream first_feed failed",
            expected_row=("combined_feed", "skipped", "upstream first_feed failed"),
        ),
        AssetJoinE2ETestCase(
            description="side by side, the feed recorded failing first is blamed, not the first listed",
            env=(("FIRST_FEED", "fail_late"), ("SECOND_FEED", "fail")),
            concurrency="4",
            build_fails=True,
            expected_calls=("first_feed", "second_feed"),
            expected_output=r"combined_feed\s+SKIP\s+upstream second_feed failed",
            expected_row=("combined_feed", "skipped", "upstream second_feed failed"),
        ),
        AssetJoinE2ETestCase(
            description="an upstream whose result can't be recorded fails alone and skips the asset",
            env=(("FIRST_FEED", "unrecordable"),),
            concurrency="1",
            build_fails=True,
            expected_calls=("first_feed", "second_feed"),
            expected_output=(
                r"(?s)first_feed\s+FAIL\s+the node ran, but its result could not be recorded: "
                r"Python node 'first_feed' produced non-JSON-serializable payload"
                r".*second_feed\s+OK.*combined_feed\s+SKIP\s+upstream first_feed failed"
            ),
            expected_row=("combined_feed", "skipped", "upstream first_feed failed"),
        ),
        AssetJoinE2ETestCase(
            description="a soft skip beside a success still runs the asset",
            env=(("FIRST_FEED", "skip"),),
            concurrency="1",
            build_fails=False,
            expected_calls=("combined_feed", "first_feed", "second_feed"),
            expected_output=r"combined_feed\s+OK",
            expected_row=("combined_feed", "success", None),
        ),
        AssetJoinE2ETestCase(
            description="two soft skips soft-skip the asset",
            env=(("FIRST_FEED", "skip"), ("SECOND_FEED", "skip")),
            concurrency="1",
            build_fails=False,
            expected_calls=("first_feed", "second_feed"),
            expected_output=r"combined_feed\s+SKIP\s+upstream first_feed was not run",
            expected_row=("combined_feed", "skipped", "upstream first_feed was not run"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_asset_reading_two_assets_when_building_then_their_outcomes_decide_whether_it_runs(
    test_case: AssetJoinE2ETestCase, tmp_path: Path
) -> None:
    build: FailedUpstreamBuild = run_failed_upstream_build(
        tmp_path=tmp_path,
        files=asset_case_files("join"),
        command=(
            "--no-color",
            "build",
            "--concurrency",
            test_case.concurrency,
            "--select",
            "+asset:combined_feed",
        ),
        env=test_case.env,
    )

    output: str = build.result.stdout + build.result.stderr
    assert (build.result.returncode != 0) == test_case.build_fails, output
    assert tuple(sorted(build.calls)) == test_case.expected_calls, output
    assert re.search(test_case.expected_output, output), output
    assert query_duckdb(
        db_path=build.project_dir / FAILED_UPSTREAM_DATABASE,
        sql=(
            "SELECT node_name, status, error_message FROM _sqlbuild_node_results "
            "WHERE node_type = 'asset' AND node_name = 'combined_feed'"
        ),
    ) == [test_case.expected_row]


@pytest.mark.parametrize(
    "test_case",
    [
        ReadSideFailureE2ETestCase(
            description="the asset reading it skips and the check names the same root",
            command=("--no-color", "build", "--exclude", "broken_feed"),
            expected_calls=("order_snapshot",),
            expected_output=(r"order_summary\s+SKIP\s+upstream order_snapshot failed",),
            expected_rows=(
                ("asset", "order_snapshot", "failed", "snapshot store offline"),
                ("asset", "order_summary", "skipped", "upstream order_snapshot failed"),
                ("check", "summary_check", "failed", "upstream order_snapshot failed"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_read_side_asset_failing_when_building_then_what_reads_it_names_the_failure(
    test_case: ReadSideFailureE2ETestCase, tmp_path: Path
) -> None:
    build: FailedUpstreamBuild = run_read_side_build(tmp_path=tmp_path, command=test_case.command)

    output: str = build.result.stdout + build.result.stderr
    assert build.result.returncode != 0, output
    assert tuple(sorted(build.calls)) == test_case.expected_calls, output
    assert all(re.search(pattern, output) for pattern in test_case.expected_output), output
    assert (
        tuple(
            query_duckdb(
                db_path=build.project_dir / FAILED_UPSTREAM_DATABASE,
                sql=(
                    "SELECT node_type, node_name, status, error_message FROM _sqlbuild_node_results "
                    "WHERE node_type IN ('asset', 'check') ORDER BY node_name"
                ),
            )
        )
        == test_case.expected_rows
    )


@pytest.mark.parametrize(
    "test_case",
    [
        ReadSideFailureE2ETestCase(
            description="--fail-fast stops the model it reads, which both assets name",
            command=("--no-color", "build", "--fail-fast", "--concurrency", "1"),
            expected_calls=(),
            expected_output=(
                r"orders\s+SKIP\s+--fail-fast stopped the build",
                r"order_snapshot\s+SKIP\s+upstream orders was not run",
                r"order_summary\s+SKIP\s+upstream orders was not run",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_fail_fast_stopping_a_read_model_when_building_then_its_readers_name_it(
    test_case: ReadSideFailureE2ETestCase, tmp_path: Path
) -> None:
    build: FailedUpstreamBuild = run_read_side_build(tmp_path=tmp_path, command=test_case.command)

    output: str = build.result.stdout + build.result.stderr
    assert build.result.returncode != 0, output
    assert tuple(sorted(build.calls)) == test_case.expected_calls, output
    assert all(re.search(pattern, output) for pattern in test_case.expected_output), output
