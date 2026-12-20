"""Compile selection on the native project graph built from the compiled project."""

import sys
from pathlib import Path
from types import CodeType

import pytest

import sqlbuild._native as native_module
from sqlbuild._native import assemble_project, build_compile_inputs, discover_project_inputs
from sqlbuild.cli.entry.main.entry import main
from sqlbuild.compiler.compile.types import CompiledProjectView
from tests.integration.src.sqlbuild.compiler.graph._test_types import (
    GraphDuringModelReadTestCase,
    NativeGraphSelectionTestCase,
    NativeGraphSelectorErrorTestCase,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import (
    MODEL_NAMES,
    ORDERS_PROJECT_FILES,
    compiled_models,
    write_files,
)
from tests.unit.src.sqlbuild.compiler.compile._helpers.helpers import (
    DUCKDB_COMPILE_ADAPTER_CONTEXT,
)

_MONITORING_TOOL: int = sys.monitoring.OPTIMIZER_ID


@pytest.mark.parametrize(
    "test_case",
    [
        NativeGraphSelectionTestCase(
            description="no selection builds one graph for the compiled project",
            select=(),
            expected_models=frozenset({"stg_orders", "orders", "customers"}),
            expected_graph_builds=1,
        ),
        NativeGraphSelectionTestCase(
            description="tag with downstream expansion",
            select=("--select", "tag:daily+"),
            expected_models=frozenset({"stg_orders", "orders"}),
            expected_graph_builds=2,
        ),
        NativeGraphSelectionTestCase(
            description="expand multiple folder matches in both directions",
            select=("--select", "+sql/models/marts+"),
            expected_models=frozenset({"stg_orders", "orders", "customers"}),
            expected_graph_builds=2,
        ),
        NativeGraphSelectionTestCase(
            description="models-rooted folder",
            select=("--select", "sql/models/marts"),
            expected_models=frozenset({"orders", "customers"}),
            expected_graph_builds=2,
        ),
        NativeGraphSelectionTestCase(
            description="name glob minus an exclusion",
            select=("--select", "*orders", "--exclude", "stg_orders"),
            expected_models=frozenset({"orders"}),
            expected_graph_builds=2,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_compile_selection_when_compiling_then_native_graph_selects_models(
    test_case: NativeGraphSelectionTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_files(project_dir=tmp_path, files=ORDERS_PROJECT_FILES)
    _ = native_module.compile_stage_work_info(reset=True)

    exit_code: int = main(
        [
            "--project-dir",
            str(tmp_path),
            "--no-color",
            "compile",
            "--no-cache",
            "--verbose",
            *test_case.select,
        ]
    )

    assert exit_code == 0
    assert compiled_models(stdout=capsys.readouterr().out) == {
        name: name in test_case.expected_models for name in sorted(MODEL_NAMES)
    }
    assert (
        native_module.compile_stage_work_info()["lineage_graph_builds"]
        == test_case.expected_graph_builds
    )


@pytest.mark.parametrize(
    "test_case",
    [
        GraphDuringModelReadTestCase(
            description="inferred columns, whose read calls Python while holding the project",
            model="customers",
            read_attribute="inferred_columns",
            expected_interrupted_calls=("EnumType.__call__",),
            expected_graph_builds=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_model_read_in_progress_when_building_lineage_graph_then_it_builds_once(
    test_case: GraphDuringModelReadTestCase,
    tmp_path: Path,
) -> None:
    write_files(project_dir=tmp_path, files=ORDERS_PROJECT_FILES)
    compiled: CompiledProjectView = assemble_project(
        inputs=build_compile_inputs(
            discovered_inputs=discover_project_inputs(project_dir=tmp_path),
            adapter_context=DUCKDB_COMPILE_ADAPTER_CONTEXT,
            run_id="test_run_id",
        )
    )
    model: object = {model.name: model for model in compiled.models}[test_case.model]
    _ = native_module.compile_stage_work_info(reset=True)
    reads_interrupted: list[str] = []

    def build_graph_inside_read(code: CodeType, offset: int) -> None:
        del offset
        sys.monitoring.set_events(_MONITORING_TOOL, 0)
        reads_interrupted.append(code.co_qualname)
        _ = compiled.lineage_graph

    sys.monitoring.use_tool_id(_MONITORING_TOOL, "lineage graph during a model read")
    sys.monitoring.register_callback(
        _MONITORING_TOOL, sys.monitoring.events.PY_START, build_graph_inside_read
    )
    sys.monitoring.set_events(_MONITORING_TOOL, sys.monitoring.events.PY_START)
    try:
        _ = getattr(model, test_case.read_attribute)
    finally:
        sys.monitoring.set_events(_MONITORING_TOOL, 0)
        sys.monitoring.register_callback(_MONITORING_TOOL, sys.monitoring.events.PY_START, None)
        sys.monitoring.free_tool_id(_MONITORING_TOOL)

    assert tuple(reads_interrupted) == test_case.expected_interrupted_calls, test_case.description
    assert (
        native_module.compile_stage_work_info()["lineage_graph_builds"]
        == test_case.expected_graph_builds
    ), test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        NativeGraphSelectorErrorTestCase(
            description="unknown name suggests the nearest model",
            select="ordrs",
            expected_error="error[S007]: unknown selector name 'ordrs'",
        ),
        NativeGraphSelectorErrorTestCase(
            description="folder outside the models root",
            select="marts/",
            expected_error="error[S012]: path selectors require an explicit root",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_compile_selector_when_compiling_then_planner_error_is_reported(
    test_case: NativeGraphSelectorErrorTestCase,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    write_files(project_dir=tmp_path, files=ORDERS_PROJECT_FILES)

    exit_code: int = main(
        ["--project-dir", str(tmp_path), "--no-color", "compile", "--select", test_case.select]
    )
    output: str = "".join(capsys.readouterr())

    assert exit_code == 1
    assert test_case.expected_error in output


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
