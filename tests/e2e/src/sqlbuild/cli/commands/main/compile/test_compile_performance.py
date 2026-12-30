"""Opt-in performance guards for large compile workloads."""

from __future__ import annotations

import logging
import statistics
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    CompilePerformanceGuardTestCase,
    CompileScalingGuardTestCase,
    DbtShapedCompilePerformanceGuardTestCase,
    InferredColumnsChainGuardTestCase,
    LayeredProductionCompilePerformanceGuardTestCase,
    MacroScalingTestCase,
    SemanticCompilePerformanceGuardTestCase,
    SqlTestHeavyCompilePerformanceGuardTestCase,
    UnionFixtureCompileScalingTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import (
    CompileBenchmarkMeasurement,
    DbtShapedCompileBenchmarkResult,
    LayeredProductionCompileBenchmarkResult,
    SemanticCompileBenchmarkResult,
    UnionFixtureCompileMeasurement,
    macro_compile_ms,
    measure_compiled_test_sql_bytes,
    measure_declared_model_columns,
    measure_model_sql_bytes,
    measure_union_fixture_compile,
    nested_macro_files,
    run_advanced_compile_benchmark,
    run_dbt_shaped_compile_benchmark,
    run_inferred_columns_chain_benchmark,
    run_layered_production_compile_benchmark,
    run_semantic_compile_benchmark,
    run_test_heavy_compile_benchmark,
    wide_macro_files,
    write_union_fixture_test_project,
)

_LOGGER: logging.Logger = logging.getLogger(__name__)


@pytest.mark.performance
@pytest.mark.parametrize(
    "test_case",
    [
        MacroScalingTestCase(
            description="typed SQL macro sections",
            sections=40,
            files=nested_macro_files,
            models=13,
            metric="model_analysis_cpu_ms",
            expected_max_ratio=3.0,
        ),
        MacroScalingTestCase(
            description="200 to 400 SQL macro calls per select",
            sections=200,
            files=wide_macro_files,
            models=40,
            metric="graph_ms",
            expected_max_ratio=2.5,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_typed_macro_calls_when_doubling_sections_then_analysis_stays_subquadratic(
    test_case: MacroScalingTestCase,
    tmp_path: Path,
) -> None:
    sizes: tuple[int, int] = (test_case.sections, 2 * test_case.sections)
    samples: dict[int, list[int]] = {size: [] for size in sizes}
    for order in (sizes, sizes[::-1], sizes):
        for sections in order:
            samples[sections].append(macro_compile_ms(tmp_path, sections, test_case))
    small: float = statistics.median(samples[sizes[0]])
    large: float = statistics.median(samples[sizes[1]])
    assert 0 < large < test_case.expected_max_ratio * small, samples


@pytest.mark.performance
@pytest.mark.parametrize(
    "test_case",
    [
        CompilePerformanceGuardTestCase(
            description="advanced 3000 model compile stays under three seconds",
            model_count=3000,
            expected_max_seconds=3.0,
        ),
        CompilePerformanceGuardTestCase(
            description="advanced 10000 model compile stays under nine seconds",
            model_count=10000,
            expected_max_seconds=9.0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_generated_advanced_project_when_compiling_then_finishes_within_budget(
    tmp_path: Path,
    test_case: CompilePerformanceGuardTestCase,
) -> None:
    elapsed_seconds: float = run_advanced_compile_benchmark(
        project_dir=tmp_path / f"advanced_{test_case.model_count}",
        model_count=test_case.model_count,
        expected_max_seconds=test_case.expected_max_seconds,
    )
    _LOGGER.info(
        f"advanced compile models={test_case.model_count} "
        f"cold={elapsed_seconds:.3f}s budget={test_case.expected_max_seconds:g}s"
    )

    assert elapsed_seconds < test_case.expected_max_seconds


@pytest.mark.performance
@pytest.mark.parametrize(
    "test_case",
    [
        CompileScalingGuardTestCase(
            description="doubling wide SQL scan events remains sub-quadratic",
            model_count=16,
            small_scan_event_lines_per_model=2000,
            large_scan_event_lines_per_model=4000,
            expected_min_small_sql_bytes=2_000_000,
            expected_min_large_sql_bytes=4_000_000,
            expected_small_scan_events=32_000,
            expected_large_scan_events=64_000,
            expected_max_seconds=8.0,
            expected_max_scaling_ratio=3.0,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_wide_scan_heavy_projects_when_doubling_sql_size_then_compile_scales_linearly(
    tmp_path: Path,
    test_case: CompileScalingGuardTestCase,
) -> None:
    small_project_dir: Path = tmp_path / "wide_small"
    large_project_dir: Path = tmp_path / "wide_large"
    small_elapsed_seconds: float = run_advanced_compile_benchmark(
        project_dir=small_project_dir,
        model_count=test_case.model_count,
        scan_event_lines_per_model=test_case.small_scan_event_lines_per_model,
        expected_max_seconds=test_case.expected_max_seconds,
    )
    large_elapsed_seconds: float = run_advanced_compile_benchmark(
        project_dir=large_project_dir,
        model_count=test_case.model_count,
        scan_event_lines_per_model=test_case.large_scan_event_lines_per_model,
        expected_max_seconds=test_case.expected_max_seconds,
    )
    scaling_ratio: float = large_elapsed_seconds / small_elapsed_seconds
    _LOGGER.info(
        f"wide compile small={small_elapsed_seconds:.3f}s large={large_elapsed_seconds:.3f}s "
        f"ratio={scaling_ratio:.3f} budget={test_case.expected_max_scaling_ratio:.1f}"
    )

    assert measure_model_sql_bytes(small_project_dir) >= test_case.expected_min_small_sql_bytes
    assert measure_model_sql_bytes(large_project_dir) >= test_case.expected_min_large_sql_bytes
    assert (
        test_case.model_count * test_case.small_scan_event_lines_per_model
        == test_case.expected_small_scan_events
    )
    assert (
        test_case.model_count * test_case.large_scan_event_lines_per_model
        == test_case.expected_large_scan_events
    )
    assert scaling_ratio < test_case.expected_max_scaling_ratio


@pytest.mark.performance
@pytest.mark.parametrize(
    "test_case",
    [
        UnionFixtureCompileScalingTestCase(
            description="quadrupling UNION ALL fixture rows keeps SQL test analysis linear",
            sql_test_count=4,
            small_fixture_rows=50,
            large_fixture_rows=200,
            measured_runs=3,
            expected_sql_tests=4,
            expected_errors=0,
            expected_max_scaling_ratio=6.0,
        ),
        UnionFixtureCompileScalingTestCase(
            description="quadrupling commented UNION ALL input fixture rows keeps SQL test analysis linear",
            sql_test_count=4,
            small_fixture_rows=50,
            large_fixture_rows=200,
            measured_runs=3,
            expected_sql_tests=4,
            expected_errors=0,
            expected_max_scaling_ratio=6.0,
            input_fixture_row_separator="\n  -- fixture row\n  UNION ALL\n",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sql_tests_with_union_all_fixtures_when_quadrupling_rows_then_analysis_scales_linearly(
    tmp_path: Path,
    test_case: UnionFixtureCompileScalingTestCase,
) -> None:
    small_project_dir: Path = tmp_path / "union_fixtures_small"
    large_project_dir: Path = tmp_path / "union_fixtures_large"
    write_union_fixture_test_project(
        project_dir=small_project_dir,
        sql_test_count=test_case.sql_test_count,
        fixture_row_count=test_case.small_fixture_rows,
        input_fixture_row_separator=test_case.input_fixture_row_separator,
    )
    write_union_fixture_test_project(
        project_dir=large_project_dir,
        sql_test_count=test_case.sql_test_count,
        fixture_row_count=test_case.large_fixture_rows,
        input_fixture_row_separator=test_case.input_fixture_row_separator,
    )
    small: UnionFixtureCompileMeasurement = measure_union_fixture_compile(
        project_dir=small_project_dir, runs=test_case.measured_runs
    )
    large: UnionFixtureCompileMeasurement = measure_union_fixture_compile(
        project_dir=large_project_dir, runs=test_case.measured_runs
    )
    scaling_ratio: float = large.analysis_native_ms / max(small.analysis_native_ms, 1)
    _LOGGER.info(
        f"union fixture compile small={small.analysis_native_ms}ms "
        f"large={large.analysis_native_ms}ms ratio={scaling_ratio:.2f} "
        f"budget={test_case.expected_max_scaling_ratio:.1f}"
    )

    assert (small.sql_tests, large.sql_tests) == (
        test_case.expected_sql_tests,
        test_case.expected_sql_tests,
    )
    assert (small.errors, large.errors) == (test_case.expected_errors, test_case.expected_errors)
    assert scaling_ratio < test_case.expected_max_scaling_ratio


@pytest.mark.performance
@pytest.mark.parametrize(
    "test_case",
    [
        DbtShapedCompilePerformanceGuardTestCase(
            description="dbt-shaped 3000 model cold and warm compiles stay within budget",
            model_count=3_000,
            expected_min_sql_bytes=18_000_000,
            expected_max_sql_bytes=25_000_000,
            expected_max_seconds=8.0,
            expected_warm_max_seconds=3.0,
        ),
        DbtShapedCompilePerformanceGuardTestCase(
            description="dbt-shaped 10000 model cold and warm compiles stay within budget",
            model_count=10_000,
            expected_min_sql_bytes=60_000_000,
            expected_max_sql_bytes=80_000_000,
            expected_max_seconds=22.0,
            expected_warm_max_seconds=9.0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_dbt_shaped_project_when_compiling_cold_and_warm_then_finishes_within_budgets(
    tmp_path: Path,
    test_case: DbtShapedCompilePerformanceGuardTestCase,
) -> None:
    project_dir: Path = tmp_path / f"dbt_shaped_{test_case.model_count}"
    result: DbtShapedCompileBenchmarkResult = run_dbt_shaped_compile_benchmark(
        project_dir=project_dir,
        model_count=test_case.model_count,
        expected_max_seconds=test_case.expected_max_seconds,
        expected_warm_max_seconds=test_case.expected_warm_max_seconds,
    )
    _LOGGER.info(
        f"dbt-shaped compile models={test_case.model_count} "
        f"cold={result.cold_seconds:.3f}s "
        f"warm_median={result.warm_median_seconds:.3f}s "
        f"warm_samples={[round(sample, 3) for sample in result.warm_samples_seconds]} "
        f"budgets={test_case.expected_max_seconds:g}s/"
        f"{test_case.expected_warm_max_seconds:g}s"
    )

    total_sql_bytes: int = measure_model_sql_bytes(project_dir)
    assert test_case.expected_min_sql_bytes <= total_sql_bytes
    assert total_sql_bytes <= test_case.expected_max_sql_bytes
    assert result.cold_seconds < test_case.expected_max_seconds
    assert result.warm_median_seconds < test_case.expected_warm_max_seconds


@pytest.mark.performance
@pytest.mark.parametrize(
    "test_case",
    [
        SqlTestHeavyCompilePerformanceGuardTestCase(
            description="1000 models and 150 chained native tests compile under seven seconds",
            model_count=1_000,
            test_count=150,
            chain_depth=5,
            fixture_row_count=120,
            expected_min_compiled_test_bytes=1_700_000,
            expected_max_seconds=7.0,
            expected_warm_max_seconds=3.0,
            expected_edit_max_seconds=4.0,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_test_heavy_project_when_compiling_then_finishes_within_budget(
    tmp_path: Path,
    test_case: SqlTestHeavyCompilePerformanceGuardTestCase,
) -> None:
    project_dir: Path = tmp_path / "test_heavy"
    cold_seconds, warm_seconds, model_edit_seconds, test_edit_seconds = (
        run_test_heavy_compile_benchmark(
            project_dir=project_dir,
            model_count=test_case.model_count,
            test_count=test_case.test_count,
            chain_depth=test_case.chain_depth,
            fixture_row_count=test_case.fixture_row_count,
            expected_max_seconds=test_case.expected_max_seconds,
            expected_warm_max_seconds=test_case.expected_warm_max_seconds,
            expected_edit_max_seconds=test_case.expected_edit_max_seconds,
        )
    )
    compiled_test_bytes: int = measure_compiled_test_sql_bytes(project_dir)
    _LOGGER.info(
        f"test-heavy compile models={test_case.model_count} tests={test_case.test_count} "
        f"compiled_test_bytes={compiled_test_bytes} cold={cold_seconds:.3f}s "
        f"warm={warm_seconds:.3f}s model_edit={model_edit_seconds:.3f}s "
        f"test_edit={test_edit_seconds:.3f}s budgets={test_case.expected_max_seconds:g}s/"
        f"{test_case.expected_warm_max_seconds:g}s/{test_case.expected_edit_max_seconds:g}s"
    )

    assert compiled_test_bytes >= test_case.expected_min_compiled_test_bytes
    assert cold_seconds < test_case.expected_max_seconds
    assert warm_seconds < test_case.expected_warm_max_seconds
    assert model_edit_seconds < test_case.expected_edit_max_seconds
    assert test_edit_seconds < test_case.expected_edit_max_seconds


@pytest.mark.performance
@pytest.mark.parametrize(
    "test_case",
    [
        LayeredProductionCompilePerformanceGuardTestCase(
            description="Layered production-shaped compile paths stay within production budgets",
            model_count=976,
            source_count=232,
            seed_count=46,
            function_count=23,
            macro_count=12,
            test_count=130,
            expected_audit_count=700,
            expected_hook_count=0,
            expected_min_model_sql_bytes=5_500_000,
            expected_max_model_sql_bytes=7_000_000,
            expected_min_compiled_test_bytes=3_000_000,
            expected_max_compiled_test_bytes=6_500_000,
            expected_cold_max_seconds=7.0,
            expected_warm_max_seconds=3.0,
            expected_edit_max_seconds=4.0,
            expected_config_edit_max_seconds=8.0,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_layered_production_project_when_compiling_and_editing_then_reports_phased_budgets(
    tmp_path: Path,
    test_case: LayeredProductionCompilePerformanceGuardTestCase,
) -> None:
    project_dir: Path = tmp_path / "layered_production"
    result: LayeredProductionCompileBenchmarkResult = run_layered_production_compile_benchmark(
        project_dir=project_dir,
        model_count=test_case.model_count,
        source_count=test_case.source_count,
        seed_count=test_case.seed_count,
        function_count=test_case.function_count,
        macro_count=test_case.macro_count,
        test_count=test_case.test_count,
        expected_cold_max_seconds=test_case.expected_cold_max_seconds,
        expected_warm_max_seconds=test_case.expected_warm_max_seconds,
        expected_edit_max_seconds=test_case.expected_edit_max_seconds,
        expected_config_edit_max_seconds=test_case.expected_config_edit_max_seconds,
    )
    measurements: dict[str, CompileBenchmarkMeasurement] = {
        "cold": result.cold,
        "warm": result.warm,
        "leaf_model_edit": result.leaf_model_edit,
        "central_model_edit": result.central_model_edit,
        "test_edit": result.test_edit,
        "macro_edit": result.macro_edit,
        "project_config_edit": result.project_config_edit,
    }
    for label, measurement in measurements.items():
        phase_text: str = " ".join(
            f"{phase}={milliseconds}ms" for phase, milliseconds in measurement.timings_ms.items()
        )
        _LOGGER.info(
            f"layered compile path={label} total={measurement.elapsed_seconds:.3f}s {phase_text}"
        )

    assert result.cold.summary == {
        "models": test_case.model_count,
        "selected_models": test_case.model_count,
        "sources": test_case.source_count,
        "seeds": test_case.seed_count,
        "selected_seeds": test_case.seed_count,
        "functions": test_case.function_count,
        "selected_functions": test_case.function_count,
        "audits": test_case.expected_audit_count,
        "tests": test_case.test_count,
        "hooks": test_case.expected_hook_count,
        "execution_layers": 54,
        "errors": 0,
        "warnings": 0,
    }
    model_sql_bytes: int = measure_model_sql_bytes(project_dir)
    compiled_test_bytes: int = measure_compiled_test_sql_bytes(project_dir)
    assert test_case.expected_min_model_sql_bytes <= model_sql_bytes
    assert model_sql_bytes <= test_case.expected_max_model_sql_bytes
    assert test_case.expected_min_compiled_test_bytes <= compiled_test_bytes
    assert compiled_test_bytes <= test_case.expected_max_compiled_test_bytes
    assert result.cold.elapsed_seconds < test_case.expected_cold_max_seconds
    assert result.warm.elapsed_seconds < test_case.expected_warm_max_seconds
    assert result.leaf_model_edit.elapsed_seconds < test_case.expected_edit_max_seconds
    assert result.central_model_edit.elapsed_seconds < test_case.expected_edit_max_seconds
    assert result.test_edit.elapsed_seconds < test_case.expected_edit_max_seconds
    assert result.macro_edit.elapsed_seconds < test_case.expected_edit_max_seconds
    assert result.project_config_edit.elapsed_seconds < test_case.expected_config_edit_max_seconds


@pytest.mark.performance
@pytest.mark.parametrize(
    "test_case",
    [
        SemanticCompilePerformanceGuardTestCase(
            description="Semantically dense compile stays within cold and warm budgets",
            model_count=976,
            source_count=232,
            seed_count=46,
            function_count=23,
            macro_count=12,
            test_count=958,
            audit_count=1_645,
            expected_min_declared_columns=30_000,
            expected_max_declared_columns=38_000,
            expected_min_model_sql_bytes=5_500_000,
            expected_max_model_sql_bytes=7_500_000,
            expected_min_compiled_test_bytes=10_000_000,
            expected_max_compiled_test_bytes=20_000_000,
            expected_cold_max_seconds=60.0,
            expected_warm_max_seconds=12.0,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_semantically_dense_project_when_compiling_then_reports_phased_budgets(
    tmp_path: Path,
    test_case: SemanticCompilePerformanceGuardTestCase,
) -> None:
    project_dir: Path = tmp_path / "semantic_compile"
    result: SemanticCompileBenchmarkResult = run_semantic_compile_benchmark(
        project_dir=project_dir,
        model_count=test_case.model_count,
        source_count=test_case.source_count,
        seed_count=test_case.seed_count,
        function_count=test_case.function_count,
        macro_count=test_case.macro_count,
        test_count=test_case.test_count,
        audit_count=test_case.audit_count,
        expected_cold_max_seconds=test_case.expected_cold_max_seconds,
        expected_warm_max_seconds=test_case.expected_warm_max_seconds,
    )
    for label, measurement in {"cold": result.cold, "warm": result.warm}.items():
        phase_text: str = " ".join(
            f"{phase}={milliseconds}ms" for phase, milliseconds in measurement.timings_ms.items()
        )
        _LOGGER.info(
            f"semantic compile path={label} total={measurement.elapsed_seconds:.3f}s {phase_text}"
        )

    assert result.cold.summary == {
        "models": test_case.model_count,
        "selected_models": test_case.model_count,
        "sources": test_case.source_count,
        "seeds": test_case.seed_count,
        "selected_seeds": test_case.seed_count,
        "functions": test_case.function_count,
        "selected_functions": test_case.function_count,
        "audits": test_case.audit_count,
        "tests": test_case.test_count,
        "hooks": 0,
        "execution_layers": 54,
        "errors": 0,
        "warnings": 0,
    }
    declared_columns: int = measure_declared_model_columns(project_dir)
    model_sql_bytes: int = measure_model_sql_bytes(project_dir)
    compiled_test_bytes: int = measure_compiled_test_sql_bytes(project_dir)
    assert test_case.expected_min_declared_columns <= declared_columns
    assert declared_columns <= test_case.expected_max_declared_columns
    assert test_case.expected_min_model_sql_bytes <= model_sql_bytes
    assert model_sql_bytes <= test_case.expected_max_model_sql_bytes
    assert test_case.expected_min_compiled_test_bytes <= compiled_test_bytes
    assert compiled_test_bytes <= test_case.expected_max_compiled_test_bytes
    assert result.cold.elapsed_seconds < test_case.expected_cold_max_seconds
    assert result.warm.elapsed_seconds < test_case.expected_warm_max_seconds


@pytest.mark.performance
@pytest.mark.parametrize(
    "test_case",
    [
        InferredColumnsChainGuardTestCase(
            description="one wave of inferred-column reads in 3000 models",
            filler_count=3000,
            depth=1,
            expected_max_ratio=1.3,
            expected_max_seconds=6.0,
        ),
        InferredColumnsChainGuardTestCase(
            description="ten waves of inferred-column reads in 3000 models",
            filler_count=3000,
            depth=10,
            expected_max_ratio=2.0,
            expected_max_seconds=8.0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_macros_reading_inferred_columns_in_waves_when_compiling_then_waves_stay_cheap(
    tmp_path: Path,
    test_case: InferredColumnsChainGuardTestCase,
) -> None:
    """Each wave of held renders adds a bounded share of a compile of the same project without them."""
    plain_seconds, reader_seconds = run_inferred_columns_chain_benchmark(
        root=tmp_path,
        filler_count=test_case.filler_count,
        depth=test_case.depth,
        expected_max_seconds=test_case.expected_max_seconds,
    )
    _LOGGER.info(
        f"inferred columns depth={test_case.depth} plain={plain_seconds:.3f}s "
        f"readers={reader_seconds:.3f}s ratio={reader_seconds / plain_seconds:.2f}"
    )

    assert reader_seconds < test_case.expected_max_seconds
    assert reader_seconds / plain_seconds < test_case.expected_max_ratio
