from __future__ import annotations

import json
import re
import subprocess
from pathlib import Path
from typing import cast

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.lineage._test_types import (
    ColumnLineageCacheCliTestCase,
    DiamondLineageTreeCliTestCase,
    LineageCacheCliTestCase,
    LineageCliTestCase,
    LineageErrorCliTestCase,
    LineageModeParityCliTestCase,
    RichColumnTraceCliTestCase,
    SemanticUsesCliTestCase,
    SharedSelectorCliTestCase,
    SharedSelectorErrorCliTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.lineage.helpers import (
    DIAMOND_EDGE_COUNT,
    DIAMOND_LAYERS,
    diamond_model_names,
    direct_uses,
    lineage_node_ids,
    prepare_diamond_lineage_project,
    prepare_edge_case_project,
    prepare_lineage_cache_project,
    upstream_transforms,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_waffle_shop,
    run_sqb,
)

NATIVE_CACHE_NAMESPACE_SUFFIX: str = "-native-v1"

_TREE_LINE: re.Pattern[str] = re.compile(r"^[│ ]*[├└]── .*$", re.MULTILINE)
_EXPANDED_DIAMOND_NODE: re.Pattern[str] = re.compile(
    r"^[│ ]*[├└]── (?![^\n]*\(already shown\))[^\n]*?(orders_(?:left_|right_)?\d+(?:\.amount)?)",
    re.MULTILINE,
)
_LINEAGE_CACHE_RELATIVE_PATH: Path = (
    Path("target/cache")
    / f"lineage{NATIVE_CACHE_NAMESPACE_SUFFIX}"
    / "v1"
    / "structural-graph.sqlite3"
)


@pytest.mark.parametrize(
    "test_case",
    (
        LineageCliTestCase(
            description="directional expansion preserves exclusions",
            command=(
                "lineage",
                "--select",
                "fact_orders",
                "--exclude",
                "stg_orders",
                "--direction",
                "upstream",
                "--depth",
                "1",
                "--format",
                "json",
            ),
            expected_exit_code=0,
            expected_node_ids=("model:fact_orders",),
            expected_edge_ids=(),
        ),
        LineageCliTestCase(
            description="tag selections expand with depth",
            command=(
                "lineage",
                "--select",
                "tag:finance",
                "--direction",
                "upstream",
                "--depth",
                "1",
                "--format",
                "json",
            ),
            expected_exit_code=0,
            expected_node_ids=("model:fact_orders", "model:stg_orders"),
            expected_edge_ids=("model:stg_orders->model:fact_orders",),
        ),
        LineageCliTestCase(
            description="path selections expand with depth and tag exclusions",
            command=(
                "lineage",
                "--select",
                "path:sql/models/staging",
                "--exclude",
                "tag:finance",
                "--direction",
                "downstream",
                "--depth",
                "1",
                "--format",
                "json",
            ),
            expected_exit_code=0,
            expected_node_ids=("model:stg_customers", "model:stg_orders"),
            expected_edge_ids=(),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_directional_selectors_when_expanding_then_depth_and_exclusions_are_respected(
    test_case: LineageCliTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_lineage_cache_project(tmp_path=tmp_path)
    staging_dir: Path = project_dir / "sql" / "models" / "staging"
    staging_dir.mkdir(parents=True)
    for name in ("stg_orders.sql", "stg_customers.sql"):
        (project_dir / "sql" / "models" / name).rename(staging_dir / name)
    (project_dir / "sql" / "models" / "fact_orders.sql").write_text(
        'MODEL (description "Test model fact_orders.", materialized view, tags [finance]);\nSELECT * FROM __ref("stg_orders")\n',
        encoding="utf-8",
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command, project_dir=project_dir
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    payload: dict[str, object] = json.loads(result.stdout)
    assert lineage_node_ids(payload=payload) == test_case.expected_node_ids


@pytest.mark.parametrize(
    "test_case",
    [
        LineageCliTestCase(
            description="renders upstream fact orders lineage json without warehouse tables",
            command=("lineage", "fact_orders", "--format", "json"),
            expected_exit_code=0,
            expected_node_ids=(
                "model:fact_orders",
                "model:stg_orders",
                "model:stg_payments",
                "seed:waffle_types",
                "source:raw_orders",
                "source:raw_payments",
                "udf:is_completed_order",
                "udf:is_completed_order_py",
            ),
            expected_edge_ids=(
                "udf:is_completed_order->model:fact_orders",
                "udf:is_completed_order_py->model:fact_orders",
                "model:stg_orders->model:fact_orders",
                "seed:waffle_types->model:fact_orders",
                "model:stg_payments->model:fact_orders",
                "source:raw_orders->model:stg_orders",
                "source:raw_payments->model:stg_payments",
            ),
        ),
        LineageCliTestCase(
            description="renders path-between selector lineage as json",
            command=(
                "lineage",
                "--select",
                "fact_orders~daily_activity_rollup",
                "--format",
                "json",
            ),
            expected_exit_code=0,
            expected_node_ids=(
                "model:daily_activity_rollup",
                "model:fact_orders",
                "model:hourly_order_activity",
                "udf:is_completed_order",
                "udf:is_completed_order_py",
            ),
            expected_edge_ids=(
                "model:hourly_order_activity->model:daily_activity_rollup",
                "udf:is_completed_order->model:fact_orders",
                "udf:is_completed_order_py->model:fact_orders",
                "model:fact_orders->model:hourly_order_activity",
            ),
        ),
        LineageCliTestCase(
            description="unions direct parents of several targets",
            command=(
                "lineage",
                "fact_orders",
                "dim_customers",
                "--direction",
                "upstream",
                "--depth",
                "1",
                "--format",
                "json",
            ),
            expected_exit_code=0,
            expected_node_ids=(
                "model:dim_customers",
                "model:fact_orders",
                "model:stg_customers",
                "model:stg_orders",
                "model:stg_payments",
                "seed:waffle_types",
                "udf:is_completed_order",
                "udf:is_completed_order_py",
            ),
            expected_edge_ids=(
                "model:stg_customers->model:dim_customers",
                "model:stg_orders->model:dim_customers",
                "model:stg_payments->model:dim_customers",
                "udf:is_completed_order->model:fact_orders",
                "udf:is_completed_order_py->model:fact_orders",
                "model:stg_orders->model:fact_orders",
                "seed:waffle_types->model:fact_orders",
                "model:stg_payments->model:fact_orders",
            ),
        ),
        LineageCliTestCase(
            description="accepts a printed kind-prefixed target",
            command=("lineage", "model:fact_orders", "--depth", "1", "--format", "json"),
            expected_exit_code=0,
            expected_node_ids=(
                "model:fact_orders",
                "model:stg_orders",
                "model:stg_payments",
                "seed:waffle_types",
                "udf:is_completed_order",
                "udf:is_completed_order_py",
            ),
            expected_edge_ids=(
                "udf:is_completed_order->model:fact_orders",
                "udf:is_completed_order_py->model:fact_orders",
                "model:stg_orders->model:fact_orders",
                "seed:waffle_types->model:fact_orders",
                "model:stg_payments->model:fact_orders",
            ),
        ),
        LineageCliTestCase(
            description="expands a selection by direction and depth",
            command=(
                "lineage",
                "--select",
                "stg_orders",
                "--direction",
                "downstream",
                "--depth",
                "1",
                "--format",
                "json",
            ),
            expected_exit_code=0,
            expected_node_ids=(
                "model:daily_order_partitioned",
                "model:daily_revenue",
                "model:dim_customers",
                "model:fact_orders",
                "model:scenario_order_prices",
                "model:stg_orders",
            ),
            expected_edge_ids=(
                "model:stg_orders->model:daily_order_partitioned",
                "model:stg_orders->model:daily_revenue",
                "model:stg_orders->model:dim_customers",
                "model:stg_orders->model:fact_orders",
                "model:stg_orders->model:scenario_order_prices",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_lineage_command_when_running_then_outputs_expected_json_graph(
    test_case: LineageCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_waffle_shop(tmp_path)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    payload: dict[str, object] = json.loads(result.stdout)
    node_ids: tuple[str, ...] = tuple(node["id"] for node in payload["nodes"])  # type: ignore[index]
    edge_ids: tuple[str, ...] = tuple(
        f"{edge['from']}->{edge['to']}"
        for edge in payload["edges"]  # type: ignore[index]
    )
    assert node_ids == test_case.expected_node_ids
    assert edge_ids == test_case.expected_edge_ids


@pytest.mark.parametrize(
    "test_case",
    (
        LineageCacheCliTestCase(
            description="unchanged project reuses structural lineage cache",
            command=("lineage", "fact_orders", "--format", "json"),
            expected_node_id="model:stg_orders",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_unchanged_project_when_lineage_runs_twice_then_reuses_structural_cache(
    test_case: LineageCacheCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_lineage_cache_project(tmp_path=tmp_path)

    first: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )
    assert first.returncode == 0, first.stdout + first.stderr
    cache_path: Path = project_dir / _LINEAGE_CACHE_RELATIVE_PATH
    first_modified_ns: int = cache_path.stat().st_mtime_ns
    second: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert second.returncode == 0, second.stdout + second.stderr
    assert json.loads(first.stdout) == json.loads(second.stdout)
    assert test_case.expected_node_id in lineage_node_ids(payload=json.loads(second.stdout))
    assert cache_path.stat().st_mtime_ns == first_modified_ns


@pytest.mark.parametrize(
    "test_case",
    (
        LineageCacheCliTestCase(
            description="authored dependency change invalidates structural lineage cache",
            command=("lineage", "fact_orders", "--json"),
            expected_node_id="model:stg_customers",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_authored_dependency_change_when_lineage_runs_then_rebuilds_structural_cache(
    test_case: LineageCacheCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_lineage_cache_project(tmp_path=tmp_path)
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )
    assert first.returncode == 0, first.stdout + first.stderr
    (project_dir / "sql/models/fact_orders.sql").write_text(
        "MODEL (description 'Test model fact_orders.', materialized view);\n\n"
        'SELECT orders.order_id FROM __ref("stg_orders") AS orders\n'
        'JOIN __ref("stg_customers") AS customers USING (customer_id)\n',
        encoding="utf-8",
    )

    second: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert second.returncode == 0, second.stdout + second.stderr
    assert test_case.expected_node_id in lineage_node_ids(payload=json.loads(second.stdout))


@pytest.mark.parametrize(
    "test_case",
    (
        LineageCacheCliTestCase(
            description="corrupt structural cache falls back to graph rebuild",
            command=("lineage", "fact_orders", "--format", "json"),
            expected_node_id="model:stg_orders",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_corrupt_structural_cache_when_lineage_runs_then_rebuilds_safely(
    test_case: LineageCacheCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_lineage_cache_project(tmp_path=tmp_path)
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )
    assert first.returncode == 0, first.stdout + first.stderr
    cache_path: Path = project_dir / _LINEAGE_CACHE_RELATIVE_PATH
    cache_path.write_bytes(b"not a sqlite database")

    second: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert second.returncode == 0, second.stdout + second.stderr
    assert test_case.expected_node_id in lineage_node_ids(payload=json.loads(second.stdout))
    assert cache_path.read_bytes().startswith(b"SQLite format 3")


@pytest.mark.parametrize(
    "test_case",
    (
        ColumnLineageCacheCliTestCase(
            description="column target retains analyzed lineage path",
            command=("lineage", "fact_orders.order_id", "--format", "json"),
            expected_source_resource="stg_orders",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_column_target_when_lineage_runs_then_bypasses_structural_cache(
    test_case: ColumnLineageCacheCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_lineage_cache_project(tmp_path=tmp_path)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert result.returncode == 0, result.stdout + result.stderr
    payload: dict[str, object] = json.loads(result.stdout)
    trace: list[dict[str, object]] = payload["trace"]  # type: ignore[assignment]
    source: dict[str, object] = trace[0]["source"]  # type: ignore[assignment]
    assert source["resource_name"] == test_case.expected_source_resource
    assert not (project_dir / _LINEAGE_CACHE_RELATIVE_PATH).exists()


@pytest.mark.parametrize(
    "test_case",
    (
        LineageErrorCliTestCase(
            description="graph operator target explains direction and depth",
            command=("lineage", "1+fact_orders"),
            expected_fragments=("C305", "--direction", "--depth"),
        ),
        LineageErrorCliTestCase(
            description="kind prefix must match the resource",
            command=("lineage", "source:fact_orders"),
            expected_fragments=("C305", "source:fact_orders"),
        ),
        LineageErrorCliTestCase(
            description="column target cannot be combined with other targets",
            command=("lineage", "fact_orders.order_id", "dim_customers"),
            expected_fragments=("C320",),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_invalid_lineage_target_when_running_then_explains_the_error(
    test_case: LineageErrorCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_waffle_shop(tmp_path)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert result.returncode == 1, result.stdout + result.stderr
    for fragment in test_case.expected_fragments:
        assert fragment in result.stderr, result.stderr


@pytest.mark.parametrize(
    "test_case",
    (
        LineageErrorCliTestCase(
            description="column trace names the setting that turns SQL analysis on",
            command=("--no-color", "lineage", "fact_orders.order_id"),
            expected_fragments=(
                "error[C307]: column lineage requires SQL analysis, which is turned off",
                "help: to trace columns, set sql_analysis = true under [settings]",
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_sql_analysis_disabled_when_tracing_a_column_then_help_names_the_setting(
    test_case: LineageErrorCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_waffle_shop(tmp_path)
    config_path: Path = project_dir / "sqlbuild_project.toml"
    config_path.write_text(
        config_path.read_text(encoding="utf-8").replace(
            "[settings]\n", "[settings]\nsql_analysis = false\n"
        ),
        encoding="utf-8",
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert result.returncode == 1, result.stdout + result.stderr
    for fragment in test_case.expected_fragments:
        assert fragment in result.stderr, result.stderr


@pytest.mark.parametrize(
    "test_case",
    (
        LineageErrorCliTestCase(
            description="job group selector with depth is refused like a job selector",
            command=("lineage", "--select", "job_group:nightly_orders_job_group", "--depth", "1"),
            expected_fragments=("C309",),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_job_group_selector_when_expanding_by_depth_then_refuses_like_a_job(
    test_case: LineageErrorCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_lineage_cache_project(tmp_path=tmp_path)
    orchestration_dir: Path = project_dir / "orchestration"
    (orchestration_dir / "jobs").mkdir(parents=True)
    (orchestration_dir / "job_groups").mkdir()
    (orchestration_dir / "jobs" / "orders_job.toml").write_text(
        'name = "orders_job"\ndescription = "Orders."\nselect = "fact_orders"\n',
        encoding="utf-8",
    )
    (orchestration_dir / "job_groups" / "nightly_orders_job_group.toml").write_text(
        'name = "nightly_orders_job_group"\ndescription = "Nightly orders."\n'
        'jobs = ["orders_job"]\n',
        encoding="utf-8",
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command,
        project_dir=project_dir,
    )

    assert result.returncode == 1, result.stdout + result.stderr
    for fragment in test_case.expected_fragments:
        assert fragment in result.stderr, result.stderr


@pytest.mark.parametrize(
    "test_case",
    (
        DiamondLineageTreeCliTestCase(
            description="downstream tree expands each shared model once",
            command=("--no-color", "lineage", "orders_0", "--direction", "downstream"),
            expected_expanded_names=diamond_model_names()[1:],
            expected_max_lines=DIAMOND_EDGE_COUNT,
        ),
        DiamondLineageTreeCliTestCase(
            description="upstream tree expands each shared model once",
            command=(
                "--no-color",
                "lineage",
                f"orders_{DIAMOND_LAYERS}",
                "--direction",
                "upstream",
            ),
            expected_expanded_names=diamond_model_names()[:-1],
            expected_max_lines=DIAMOND_EDGE_COUNT,
        ),
        DiamondLineageTreeCliTestCase(
            description="both-direction tree expands each shared model once",
            command=(
                "--no-color",
                "lineage",
                f"orders_{DIAMOND_LAYERS // 2}",
                "--direction",
                "both",
            ),
            expected_expanded_names=(
                diamond_model_names()[: 3 * (DIAMOND_LAYERS // 2)]
                + diamond_model_names()[3 * (DIAMOND_LAYERS // 2) + 1 :]
            ),
            expected_max_lines=DIAMOND_EDGE_COUNT,
        ),
        DiamondLineageTreeCliTestCase(
            description="upstream column trace expands each shared column once",
            command=(
                "--no-color",
                "lineage",
                f"orders_{DIAMOND_LAYERS}.amount",
                "--direction",
                "upstream",
            ),
            expected_expanded_names=(
                f"orders_left_{DIAMOND_LAYERS}.amount",
                f"orders_right_{DIAMOND_LAYERS}.amount",
                f"orders_{DIAMOND_LAYERS - 1}.amount",
            ),
            expected_max_lines=DIAMOND_EDGE_COUNT,
        ),
        DiamondLineageTreeCliTestCase(
            description="downstream column trace expands each shared column once",
            command=(
                "--no-color",
                "lineage",
                "orders_0.amount",
                "--direction",
                "downstream",
            ),
            expected_expanded_names=(
                "orders_left_1.amount",
                "orders_right_1.amount",
                "orders_1.amount",
            ),
            expected_max_lines=DIAMOND_EDGE_COUNT,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_diamond_dependencies_when_rendering_lineage_tree_then_output_stays_linear(
    test_case: DiamondLineageTreeCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_diamond_lineage_project(tmp_path=tmp_path)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command, project_dir=project_dir
    )

    assert result.returncode == 0, result.stdout + result.stderr
    tree_lines: list[str] = _TREE_LINE.findall(result.stdout)
    expanded_nodes: list[str] = _EXPANDED_DIAMOND_NODE.findall(result.stdout)
    assert len(tree_lines) <= test_case.expected_max_lines
    assert len(expanded_nodes) == len(set(expanded_nodes))
    assert set(test_case.expected_expanded_names) <= set(expanded_nodes)


@pytest.mark.parametrize(
    "test_case",
    (
        SharedSelectorCliTestCase(
            description="models-rooted path",
            selector="path:sql/models/staging",
            expected_node_ids=("model:stg_customers", "model:stg_orders", "model:stg_payments"),
            expected_selected_models=3,
            expected_selected_functions=0,
        ),
        SharedSelectorCliTestCase(
            description="name glob",
            selector="stg_*",
            expected_node_ids=("model:stg_customers", "model:stg_orders", "model:stg_payments"),
            expected_selected_models=3,
            expected_selected_functions=0,
        ),
        SharedSelectorCliTestCase(
            description="path and tag intersection, without functions only upstream models call",
            selector="path:sql/models/marts,tag:acceptance",
            expected_node_ids=(
                "model:daily_activity_rollup",
                "model:hourly_activity_with_daily_context",
            ),
            expected_selected_models=2,
            expected_selected_functions=0,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_selector_when_running_lineage_and_compile_then_both_select_the_same_resources(
    test_case: SharedSelectorCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_waffle_shop(tmp_path)

    lineage: subprocess.CompletedProcess[str] = run_sqb(
        command=("lineage", "--select", test_case.selector, "--format", "json"),
        project_dir=project_dir,
    )
    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("compile", "--select", test_case.selector, "--json"),
        project_dir=project_dir,
    )

    assert lineage.returncode == 0, lineage.stdout + lineage.stderr
    assert compiled.returncode == 0, compiled.stdout + compiled.stderr
    summary: dict[str, int] = json.loads(compiled.stdout)["summary"]
    assert lineage_node_ids(payload=json.loads(lineage.stdout)) == test_case.expected_node_ids
    assert summary["selected_models"] == test_case.expected_selected_models
    assert summary["selected_functions"] == test_case.expected_selected_functions


@pytest.mark.parametrize(
    "test_case",
    (
        SharedSelectorErrorCliTestCase(
            description="path without the models root",
            selector="path:staging",
            expected_fragment="error[S012]",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_invalid_selector_when_running_lineage_and_compile_then_both_report_it(
    test_case: SharedSelectorErrorCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_waffle_shop(tmp_path)

    results: tuple[subprocess.CompletedProcess[str], ...] = tuple(
        run_sqb(command=command, project_dir=project_dir)
        for command in (
            ("--no-color", "lineage", "--select", test_case.selector),
            ("--no-color", "compile", "--select", test_case.selector),
        )
    )

    for result in results:
        assert result.returncode == 1, result.stdout + result.stderr
        assert test_case.expected_fragment in result.stdout + result.stderr


@pytest.mark.parametrize(
    "test_case",
    (
        RichColumnTraceCliTestCase(
            description="a qualified star reads only its own table",
            target="orders_with_customers.customer_id",
            expected_trace=(("raw_orders", "customer_id", "star", "medium"),),
        ),
        RichColumnTraceCliTestCase(
            description="a joined table's column outside the qualified star is no output",
            target="orders_with_customers.signup_channel",
            expected_trace=(),
        ),
        RichColumnTraceCliTestCase(
            description="an explicit column beside the star keeps its direct edge",
            target="orders_with_customers.customer_name",
            expected_trace=(("raw_customers", "customer_name", "direct", "high"),),
        ),
        RichColumnTraceCliTestCase(
            description="a CASE condition over an expression source's column is an upstream",
            target="refund_amounts.refunded",
            expected_trace=(
                ("raw_refunds", "amount", "expression", "high"),
                ("raw_refunds", "refund_id", "expression", "high"),
            ),
        ),
        RichColumnTraceCliTestCase(
            description="a cast inside a CTE selected unchanged reads as a cast",
            target="order_amounts.amount",
            expected_trace=(("raw_orders", "amount", "cast", "high"),),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_stars_and_casts_when_tracing_rich_column_lineage_then_edges_match_the_query(
    test_case: RichColumnTraceCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_edge_case_project(tmp_path=tmp_path, edge_case="rich_lineage")

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("lineage", test_case.target, "--direction", "upstream", "--json"),
        project_dir=project_dir,
    )

    assert result.returncode == 0, result.stdout + result.stderr
    payload: dict[str, object] = json.loads(result.stdout)
    assert payload["metadata"] == {
        "mode": "rich",
        "max_depth": None,
        "analyzed_models": 1,
        "truncated": False,
    }
    trace: list[dict[str, dict[str, str] | str]] = payload["trace"]  # type: ignore[assignment]
    assert (
        tuple(
            (
                cast(dict[str, str], edge["source"])["resource_name"],
                cast(dict[str, str], edge["source"])["column_name"],
                edge["transform"],
                edge["confidence"],
            )
            for edge in trace
        )
        == test_case.expected_trace
    )


@pytest.mark.parametrize(
    "test_case",
    (
        LineageModeParityCliTestCase(
            description="a cast of one column reads as a cast",
            target="order_casts.customer_number",
            expected_transforms=("cast",),
        ),
        LineageModeParityCliTestCase(
            description="a cast of a computed value reads as an expression",
            target="order_casts.amount_with_customer",
            expected_transforms=("expression", "expression"),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_cast_column_when_tracing_fast_and_rich_lineage_then_both_label_it_alike(
    test_case: LineageModeParityCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_edge_case_project(tmp_path=tmp_path, edge_case="rich_lineage")

    fast: tuple[str, ...] = upstream_transforms(
        project_dir=project_dir, target=test_case.target, mode="fast"
    )
    rich: tuple[str, ...] = upstream_transforms(
        project_dir=project_dir, target=test_case.target, mode="rich"
    )

    assert fast == test_case.expected_transforms
    assert rich == test_case.expected_transforms


@pytest.mark.parametrize(
    "test_case",
    (
        SemanticUsesCliTestCase(
            description="join, grouping, ordering and window uses, and a filter inside a CTE",
            model="region_totals",
            expected_uses=(
                ("join_on", "source:raw_customers.customer_id", "c.customer_id"),
                ("group_by", "source:raw_customers.region", "c.region"),
                ("order_by", "source:raw_customers.region", "c.region"),
                ("window_partition_by", "source:raw_customers.region", "c.region"),
                ("where", "source:raw_orders.status", "status"),
            ),
        ),
        SemanticUsesCliTestCase(
            description="USING, an unqualified filter and QUALIFY window columns",
            model="first_region_orders",
            expected_uses=(
                ("join_using", "source:raw_orders.customer_id", "customer_id"),
                ("join_using", "source:raw_customers.customer_id", "customer_id"),
                ("where", "source:raw_orders.amount", "amount"),
                ("qualify", "source:raw_customers.region", "region"),
                ("qualify", "source:raw_orders.order_id", "order_id"),
            ),
        ),
        SemanticUsesCliTestCase(
            description="a comma after a join, and a CTE's qualified star that lists only its relation",
            model="joined_orders",
            expected_uses=(
                ("join_on", "source:raw_customers.customer_id", "c.customer_id"),
                ("where", "source:raw_customers.region", "region"),
                ("where", "source:raw_orders.status", "p.status"),
                ("join_on", "source:raw_orders.customer_id", "o.customer_id"),
                ("join_on", "source:raw_customers.customer_id", "c.customer_id"),
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_filters_and_joins_when_listing_direct_uses_then_each_names_its_relation_column_and_clause(
    test_case: SemanticUsesCliTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_edge_case_project(tmp_path=tmp_path, edge_case="semantic_uses")

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "lineage", test_case.model, "--include-uses"),
        project_dir=project_dir,
    )

    assert result.returncode == 0, result.stdout + result.stderr
    uses: list[tuple[str, str, str]] = direct_uses(stdout=result.stdout, model=test_case.model)
    assert sorted(uses) == sorted(test_case.expected_uses)
