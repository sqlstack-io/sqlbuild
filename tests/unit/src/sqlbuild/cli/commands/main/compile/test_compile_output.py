from __future__ import annotations

import json
from dataclasses import replace
from typing import cast

import pytest

from sqlbuild._native import (
    CompiledObjectKey,
    CompiledResourceType,
    CompileLineageMode,
    CompileModelConfig,
    ProjectColumnLineage,
    ProjectGraph,
    SqlHookEntry,
    WrittenTarget,
    compiled_model_record,
    format_compile_json,
    format_compile_text,
    project_with,
)
from sqlbuild.compiler.compile.types import CompiledModelView
from tests.unit.src.sqlbuild.cli.commands.main.compile._test_types import (
    CompileJsonExecutionLayersTestCase,
    CompileJsonLargeIntegerTestCase,
    CompileRichLineageOutputTestCase,
    CompileSelectedJsonOutputTestCase,
    CompileSelectedOutputTestCase,
    CompileTextColorTestCase,
    CompileTextOutputTestCase,
)
from tests.unit.src.sqlbuild.cli.commands.main.compile.helpers import (
    build_compile_output_graph,
    build_compile_output_model_names,
    build_linear_compile_output_graph,
)


@pytest.mark.parametrize(
    "test_case",
    (
        CompileJsonLargeIntegerTestCase(
            description="preserves integer above unsigned 64-bit range",
            expected_value=2**64,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_large_hook_integer_when_formatting_json_then_preserves_value(
    test_case: CompileJsonLargeIntegerTestCase,
) -> None:
    graph: ProjectGraph = build_compile_output_graph(model_names=("orders",))
    model: CompiledModelView = replace(
        compiled_model_record(graph.project.models[0]),
        config=CompileModelConfig(
            values={
                "pre_hooks": [
                    SqlHookEntry(
                        statement="SELECT 1",
                        name="record_order",
                        kwargs={"order_id": test_case.expected_value},
                    )
                ]
            }
        ),
    )
    graph = ProjectGraph(
        project=project_with(project=graph.project, models=(model,)), native=graph.native
    )

    payload: dict[str, object] = json.loads(
        format_compile_json(
            graph=graph,
            written=WrittenTarget(
                model_count=1,
                seed_count=0,
                function_count=0,
                audit_count=0,
                test_count=0,
                target_dir=model.relative_path.parent.parent / "target",
            ),
            manifest=False,
            timings_ms={},
            lineage=None,
            diagnostics=(),
        )
    )
    resources: dict[str, object] = cast(dict[str, object], payload["resources"])
    models: list[dict[str, object]] = cast(list[dict[str, object]], resources["models"])
    hooks: list[dict[str, object]] = cast(list[dict[str, object]], models[0]["pre_hooks"])

    assert cast(dict[str, object], hooks[0]["kwargs"])["order_id"] == test_case.expected_value


@pytest.mark.parametrize(
    "test_case",
    (
        CompileTextOutputTestCase(
            description="aligns long names and pluralizes singular resource counts",
            model_count=3,
            expected_fragments=(
                "Compile ready  3 models",
                "short                                            OK   0 columns",
                "hourly_activity_with_daily_context               OK   0 columns",
                "extremely_long_model_name_that_should_be_trun... OK   0 columns",
                "\u2713 Project compiled  3 models, 0 seeds, 0 functions, 0 errors, 0 warnings",
            ),
        ),
        CompileTextOutputTestCase(
            description="caps human model list and leaves json guidance",
            model_count=101,
            expected_fragments=(
                "Compile ready  101 models",
                "  Showing 100 of 101 models.",
                "  Use --json for the full compile report.",
                "\u2713 Project compiled  101 models, 0 seeds, 0 functions, 0 errors, 0 warnings",
            ),
            unexpected_fragments=("model_100",),
        ),
        CompileTextOutputTestCase(
            description="without verbose a clean compile lists no models",
            model_count=3,
            expected_fragments=(
                "Compile ready  3 models",
                "\u2713 Project compiled  3 models, 0 seeds, 0 functions, 0 errors, 0 warnings",
            ),
            unexpected_fragments=("short", "OK   0 columns", "Showing"),
            verbose=False,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_compiled_project_when_formatting_compile_text_then_matches_expected_shape(
    test_case: CompileTextOutputTestCase,
) -> None:
    graph: ProjectGraph = build_compile_output_graph(
        model_names=build_compile_output_model_names(test_case.model_count)
    )
    output: str = format_compile_text(
        graph=graph,
        written=WrittenTarget(
            model_count=test_case.model_count,
            seed_count=0,
            function_count=0,
            audit_count=0,
            test_count=0,
            target_dir=graph.project.models[0].relative_path.parent.parent / "target",
        ),
        manifest=False,
        lineage=None,
        diagnostics=(),
        use_color=False,
        verbose=test_case.verbose,
    )

    for fragment in test_case.expected_fragments:
        assert fragment in output
    for fragment in test_case.unexpected_fragments:
        assert fragment not in output
    assert "\033[" not in output


@pytest.mark.parametrize(
    "test_case",
    [
        CompileSelectedOutputTestCase(
            description="shows only explicitly selected models",
            selected_model_names=frozenset({"customers"}),
            expected_fragments=(
                "Compile ready  1 model",
                "customers",
                "Project compiled  1 model",
            ),
            unexpected_fragments=("orders", "joined"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_compile_selection_when_formatting_text_then_reports_only_selected_models(
    test_case: CompileSelectedOutputTestCase,
) -> None:
    graph: ProjectGraph = build_compile_output_graph(model_names=("orders", "customers", "joined"))
    selected_keys: frozenset[CompiledObjectKey] = frozenset(
        CompiledObjectKey(resource_type=CompiledResourceType.MODEL, name=name)
        for name in test_case.selected_model_names
    )

    output: str = format_compile_text(
        graph=graph,
        written=WrittenTarget(
            model_count=3,
            seed_count=0,
            function_count=0,
            audit_count=0,
            test_count=0,
            target_dir=graph.project.models[0].relative_path.parent.parent / "target",
        ),
        manifest=False,
        lineage=None,
        diagnostics=(),
        use_color=False,
        selected_keys=selected_keys,
        verbose=True,
    )

    for fragment in test_case.expected_fragments:
        assert fragment in output
    for fragment in test_case.unexpected_fragments:
        assert fragment not in output


@pytest.mark.parametrize(
    "test_case",
    [
        CompileSelectedJsonOutputTestCase(
            description="reports selected resource counts separately from project counts",
            selected_model_names=frozenset({"customers"}),
            expected_selected_models=1,
            expected_selected_seeds=0,
            expected_selected_functions=0,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_compile_selection_when_formatting_json_then_reports_selected_counts(
    test_case: CompileSelectedJsonOutputTestCase,
) -> None:
    graph: ProjectGraph = build_compile_output_graph(model_names=("orders", "customers", "joined"))
    selected_keys: frozenset[CompiledObjectKey] = frozenset(
        CompiledObjectKey(resource_type=CompiledResourceType.MODEL, name=name)
        for name in test_case.selected_model_names
    )

    payload: dict[str, object] = json.loads(
        format_compile_json(
            graph=graph,
            written=WrittenTarget(
                model_count=3,
                seed_count=0,
                function_count=0,
                audit_count=0,
                test_count=0,
                target_dir=graph.project.models[0].relative_path.parent.parent / "target",
            ),
            manifest=False,
            timings_ms={},
            lineage=None,
            diagnostics=(),
            selected_keys=selected_keys,
        )
    )
    summary: dict[str, int] = cast(dict[str, int], payload["summary"])

    assert summary["selected_models"] == test_case.expected_selected_models
    assert summary["selected_seeds"] == test_case.expected_selected_seeds
    assert summary["selected_functions"] == test_case.expected_selected_functions


@pytest.mark.parametrize(
    "test_case",
    (
        CompileRichLineageOutputTestCase(
            description="points rich analysis users to the lineage command",
            expected_fragment=(
                "Column lineage: rich analysis complete; "
                "inspect with sqb lineage <model>[.<column>]"
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_rich_lineage_when_formatting_compile_text_then_points_to_lineage_command(
    test_case: CompileRichLineageOutputTestCase,
) -> None:
    graph: ProjectGraph = build_compile_output_graph(model_names=("orders",))

    output: str = format_compile_text(
        graph=graph,
        written=WrittenTarget(
            model_count=1,
            seed_count=0,
            function_count=0,
            audit_count=0,
            test_count=0,
            target_dir=graph.project.models[0].relative_path.parent.parent / "target",
        ),
        manifest=False,
        lineage=ProjectColumnLineage(models={}, edges=()),
        diagnostics=(),
        lineage_mode=CompileLineageMode.RICH,
        use_color=False,
    )

    assert test_case.expected_fragment in output


@pytest.mark.parametrize(
    "test_case",
    [
        CompileJsonExecutionLayersTestCase(
            description="counts deep linear graph layers without recursion",
            model_count=1100,
            expected_execution_layers=1100,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_deep_linear_project_when_formatting_compile_json_then_counts_execution_layers(
    test_case: CompileJsonExecutionLayersTestCase,
) -> None:
    graph: ProjectGraph = build_linear_compile_output_graph(model_count=test_case.model_count)

    output: str = format_compile_json(
        graph=graph,
        written=WrittenTarget(
            model_count=test_case.model_count,
            seed_count=0,
            function_count=0,
            audit_count=0,
            test_count=0,
            target_dir=graph.project.models[0].relative_path.parent.parent / "target",
        ),
        manifest=False,
        timings_ms={},
        lineage=None,
        diagnostics=(),
    )
    payload: dict[str, object] = json.loads(output)
    summary: object = payload["summary"]

    assert isinstance(summary, dict)
    assert summary["execution_layers"] == test_case.expected_execution_layers


@pytest.mark.parametrize(
    "test_case",
    [
        CompileTextColorTestCase(
            description="styles compile summary and model rows semantically",
            expected_fragments=(
                "\033[34m\033[1mCompile ready\033[0m  \033[2m3 models\033[0m",
                "short",
                "\033[32mOK\033[0m",
                "\033[2m0 columns\033[0m",
                "\033[32m\u2713\033[0m Project compiled",
                "\033[2mWrote:\033[0m",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_compiled_project_when_formatting_compile_text_with_color_then_styles_semantic_parts(
    test_case: CompileTextColorTestCase,
) -> None:
    graph: ProjectGraph = build_compile_output_graph(
        model_names=build_compile_output_model_names(3)
    )
    output: str = format_compile_text(
        graph=graph,
        written=WrittenTarget(
            model_count=3,
            seed_count=0,
            function_count=0,
            audit_count=0,
            test_count=0,
            target_dir=graph.project.models[0].relative_path.parent.parent / "target",
        ),
        manifest=False,
        lineage=None,
        diagnostics=(),
        use_color=True,
        verbose=True,
    )

    for fragment in test_case.expected_fragments:
        assert fragment in output
