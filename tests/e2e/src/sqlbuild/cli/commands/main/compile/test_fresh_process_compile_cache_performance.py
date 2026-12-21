"""Fresh-process cache guards for representative semantic projects."""

from __future__ import annotations

import logging
from pathlib import Path
from typing import cast

import pytest

from scripts.cold_compile_performance.main.assert_required_cgroup_memory_limit import (
    assert_required_cgroup_memory_limit,
)
from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    FreshProcessCompileCachePerformanceGuardTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import (
    FreshProcessCompileBenchmarkResult,
    FreshProcessCompileCacheBenchmarkResult,
    assert_complete_compile_cache_hit,
    assert_successful_compile_cache_payload,
    fresh_process_compile_cache_metrics,
    measure_runner_calibration,
    run_fresh_process_compile_cache_benchmark,
)

_LOGGER: logging.Logger = logging.getLogger(__name__)
_GIB: int = 1024 * 1024 * 1024
_MIB: int = 1024 * 1024
_MAX_WARM_TO_COLD_RATIO: float = 0.70
# The warm run after a project-wide rewrite re-reads every unchanged artifact to compare it; under
# the CI memory cap those files have already left the page cache, so it reads them back from disk.
_MAX_AFTER_PROJECT_REWRITE_TO_COLD_RATIO: float = 0.8
_MAX_EDIT_TO_COLD_RATIO: float = 0.70
# Writing the cache during a cold compile must stay a small same-runner cost over --no-cache.
# CPU time is the tight guard because it is steady on shared runners; the looser wall-time
# backstop still catches lost parallelism, lock waits and write I/O regressions.
_MAX_CACHE_WRITE_CPU_OVERHEAD_RATIO: float = 1.25
_MAX_CACHE_WRITE_WALL_OVERHEAD_RATIO: float = 1.35


@pytest.mark.performance
@pytest.mark.cache_compile_performance
@pytest.mark.parametrize(
    "test_case",
    [
        FreshProcessCompileCachePerformanceGuardTestCase(
            description="models_3000_fresh_process_compile_cache_stays_incremental",
            model_count=3_000,
            source_count=713,
            seed_count=141,
            function_count=71,
            macro_count=500,
            test_count=2_945,
            audit_count=5_056,
            # Default SQL Rules scale 9.0 s by the CI cost over select = []: 1.17x cold and
            # 1.24x for the project-config edit, which reruns every rule.
            expected_cold_max_wall_seconds=10.5,
            expected_warm_max_wall_seconds=4.5,
            expected_edit_max_wall_seconds=4.5,
            expected_project_config_edit_max_wall_seconds=11.2,
            expected_max_warm_to_cold_ratio=_MAX_WARM_TO_COLD_RATIO,
            expected_max_edit_to_cold_ratio=_MAX_EDIT_TO_COLD_RATIO,
            expected_max_cache_write_cpu_overhead_ratio=_MAX_CACHE_WRITE_CPU_OVERHEAD_RATIO,
            expected_max_cache_write_wall_overhead_ratio=_MAX_CACHE_WRITE_WALL_OVERHEAD_RATIO,
            expected_max_rss_bytes=1152 * _MIB,
            expected_max_cache_bytes=96 * _MIB,
            expected_cold_fingerprint=(
                "a0f8c23607d883517d3611d269842b1ab0ba1721c4bdafe4c1795a717d764d37"
            ),
            expected_leaf_edit_fingerprint=(
                "ddc2d0ffbafa4691e1b4606d2f9aaa726a7510160ae055a8649ac335b4e8058c"
            ),
            expected_macro_edit_fingerprint=(
                "a7ae341a0171a9996584d83cee63976f096942df3f4618e86030b3241de9eeab"
            ),
            expected_project_config_fingerprint=(
                "1d8bfa0c3051d55fdfc70371c0e4bb676581e327101c2fbb5e63db0945a9346b"
            ),
            macro_call_interval=6,
            scoped_macros=True,
            expected_macro_edit_misses=1,
        ),
        FreshProcessCompileCachePerformanceGuardTestCase(
            description="models_3000_fresh_process_compiler_only_compile_cache_stays_incremental",
            model_count=3_000,
            source_count=713,
            seed_count=141,
            function_count=71,
            macro_count=500,
            test_count=2_945,
            audit_count=5_056,
            # The one select = [] guard: the same runner as its default Rules twin, previous budgets.
            expected_cold_max_wall_seconds=9.0,
            expected_warm_max_wall_seconds=4.5,
            expected_edit_max_wall_seconds=4.5,
            expected_project_config_edit_max_wall_seconds=9.0,
            expected_max_warm_to_cold_ratio=_MAX_WARM_TO_COLD_RATIO,
            expected_max_edit_to_cold_ratio=_MAX_EDIT_TO_COLD_RATIO,
            expected_max_cache_write_cpu_overhead_ratio=_MAX_CACHE_WRITE_CPU_OVERHEAD_RATIO,
            expected_max_cache_write_wall_overhead_ratio=_MAX_CACHE_WRITE_WALL_OVERHEAD_RATIO,
            expected_max_rss_bytes=1152 * _MIB,
            expected_max_cache_bytes=96 * _MIB,
            expected_cold_fingerprint=(
                "a0f8c23607d883517d3611d269842b1ab0ba1721c4bdafe4c1795a717d764d37"
            ),
            expected_leaf_edit_fingerprint=(
                "ddc2d0ffbafa4691e1b4606d2f9aaa726a7510160ae055a8649ac335b4e8058c"
            ),
            expected_macro_edit_fingerprint=(
                "a7ae341a0171a9996584d83cee63976f096942df3f4618e86030b3241de9eeab"
            ),
            expected_project_config_fingerprint=(
                "1d8bfa0c3051d55fdfc70371c0e4bb676581e327101c2fbb5e63db0945a9346b"
            ),
            macro_call_interval=6,
            scoped_macros=True,
            expected_macro_edit_misses=1,
            compiler_only=True,
        ),
        FreshProcessCompileCachePerformanceGuardTestCase(
            description="models_5000_fresh_process_compile_cache_stays_incremental",
            model_count=5_000,
            source_count=1_189,
            seed_count=236,
            function_count=118,
            macro_count=834,
            test_count=4_908,
            audit_count=8_427,
            # Default SQL Rules scale 14.5 s by the CI cost over select = []: 1.18x cold and
            # 1.24x for the project-config edit, which reruns every rule.
            expected_cold_max_wall_seconds=17.1,
            expected_warm_max_wall_seconds=7.0,
            expected_edit_max_wall_seconds=7.0,
            expected_project_config_edit_max_wall_seconds=18.0,
            expected_max_warm_to_cold_ratio=_MAX_WARM_TO_COLD_RATIO,
            expected_max_edit_to_cold_ratio=_MAX_EDIT_TO_COLD_RATIO,
            expected_max_cache_write_cpu_overhead_ratio=_MAX_CACHE_WRITE_CPU_OVERHEAD_RATIO,
            expected_max_cache_write_wall_overhead_ratio=_MAX_CACHE_WRITE_WALL_OVERHEAD_RATIO,
            expected_max_rss_bytes=1664 * _MIB,
            expected_max_cache_bytes=160 * _MIB,
            expected_cold_fingerprint=(
                "4fd220e29271ab65a6e083d18ab1e387e2e7633a6b4f0cdc4a7b58833bab22ab"
            ),
            expected_leaf_edit_fingerprint=(
                "01da233662740a9469295ddc01d09df0fb633c495dacf797e147a20911248369"
            ),
            expected_macro_edit_fingerprint=(
                "a347cd1b068c701a5e49b248827814924255329ef43e226b177e60785723f9b1"
            ),
            expected_project_config_fingerprint=(
                "6708217f69e8b3b12c0170e2e4932cd0f05b52c6dfa09c7dd23c14d16ccda6f4"
            ),
            macro_call_interval=6,
            scoped_macros=True,
            expected_macro_edit_misses=1,
        ),
        FreshProcessCompileCachePerformanceGuardTestCase(
            description="models_10000_fresh_process_compile_cache_stays_incremental",
            model_count=10_000,
            source_count=2_377,
            seed_count=471,
            function_count=236,
            macro_count=1_667,
            test_count=9_816,
            audit_count=16_855,
            # Default SQL Rules scale 28.0 s by the CI cost over select = []: 1.20x cold and
            # 1.32x for the project-config edit, which reruns every rule.
            expected_cold_max_wall_seconds=33.6,
            expected_warm_max_wall_seconds=14.0,
            expected_edit_max_wall_seconds=13.5,
            expected_project_config_edit_max_wall_seconds=37.0,
            expected_max_warm_to_cold_ratio=_MAX_WARM_TO_COLD_RATIO,
            expected_max_edit_to_cold_ratio=_MAX_EDIT_TO_COLD_RATIO,
            expected_max_cache_write_cpu_overhead_ratio=_MAX_CACHE_WRITE_CPU_OVERHEAD_RATIO,
            expected_max_cache_write_wall_overhead_ratio=_MAX_CACHE_WRITE_WALL_OVERHEAD_RATIO,
            # Temporary memory exception (2026-10-10); remove after conversion optimisation.
            expected_max_rss_bytes=3008 * _MIB,
            expected_max_cache_bytes=320 * _MIB,
            expected_cold_fingerprint=(
                "4f29523f5ad46663b98976c41ab403b322faa15898f63cdf7fcc6d7c571034a9"
            ),
            expected_leaf_edit_fingerprint=(
                "b9c12297c8bd9b4031b8c50694b95da95b4840cc25b6b78e0fb243cab9f2de01"
            ),
            expected_macro_edit_fingerprint=(
                "dd06e31829efa3d0b1bec462be0cd284cd92fcb1131cdb41719ac459711e8a37"
            ),
            expected_project_config_fingerprint=(
                "ab78307a87839eb97badba638f718f2bfe48f67bd2c18b3a794fe6e36658202c"
            ),
            macro_call_interval=6,
            scoped_macros=True,
            expected_macro_edit_misses=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_semantic_project_when_compiling_across_processes_then_cache_is_incremental(
    tmp_path: Path,
    test_case: FreshProcessCompileCachePerformanceGuardTestCase,
) -> None:
    assert_required_cgroup_memory_limit()
    # Fixed work that does not depend on SQLBuild scales the wall budgets on a slower runner
    # class; the in-job ratios below and the same-runner ratio jobs catch a slower compiler.
    factor: float = measure_runner_calibration().factor
    cold_budget: float = test_case.expected_cold_max_wall_seconds * factor
    warm_budget: float = test_case.expected_warm_max_wall_seconds * factor
    edit_budget: float = test_case.expected_edit_max_wall_seconds * factor
    project_config_edit_budget: float = (
        test_case.expected_project_config_edit_max_wall_seconds * factor
    )
    print(
        f"fresh-process cache models={test_case.model_count} cold_budget={cold_budget:.2f}s "
        f"warm_budget={warm_budget:.2f}s edit_budget={edit_budget:.2f}s "
        f"project_config_edit_budget={project_config_edit_budget:.2f}s",
        flush=True,
    )
    result: FreshProcessCompileCacheBenchmarkResult = run_fresh_process_compile_cache_benchmark(
        project_dir=tmp_path / f"semantic_cache_{test_case.model_count}",
        model_count=test_case.model_count,
        source_count=test_case.source_count,
        seed_count=test_case.seed_count,
        function_count=test_case.function_count,
        macro_count=test_case.macro_count,
        test_count=test_case.test_count,
        audit_count=test_case.audit_count,
        expected_cold_max_wall_seconds=cold_budget,
        expected_warm_max_wall_seconds=warm_budget,
        expected_edit_max_wall_seconds=edit_budget,
        expected_project_config_edit_max_wall_seconds=project_config_edit_budget,
        macro_call_interval=test_case.macro_call_interval,
        scoped_macros=test_case.scoped_macros,
        compiler_only=test_case.compiler_only,
    )
    measurements: dict[str, FreshProcessCompileBenchmarkResult] = {
        "cache_disabled": result.cache_disabled,
        "cold": result.cold,
        "warm": result.warm,
        "leaf_edit": result.leaf_edit,
        "after_leaf_edit": result.after_leaf_edit,
        "macro_edit": result.macro_edit,
        "after_macro_edit": result.after_macro_edit,
        "project_config_edit": result.project_config_edit,
        "after_project_config_edit": result.after_project_config_edit,
    }
    for label, measurement in measurements.items():
        _LOGGER.info(
            "fresh-process cache models=%d path=%s wall=%.3fs cpu=%.3fs peak_rss_bytes=%d "
            "fingerprint=%s metrics=%s",
            test_case.model_count,
            label,
            measurement.elapsed_seconds,
            measurement.cpu_seconds,
            measurement.peak_rss_bytes,
            measurement.semantic_fingerprint,
            fresh_process_compile_cache_metrics(measurement),
        )
    for measurement in measurements.values():
        assert_successful_compile_cache_payload(measurement=measurement, test_case=test_case)
        assert measurement.peak_rss_bytes < test_case.expected_max_rss_bytes

    assert result.cold.elapsed_seconds < cold_budget
    cache_write_wall_ratio: float = (
        result.cold.elapsed_seconds / result.cache_disabled.elapsed_seconds
    )
    cache_write_cpu_ratio: float = result.cold.cpu_seconds / result.cache_disabled.cpu_seconds
    _LOGGER.info(
        "fresh-process cache models=%d cache-write overhead wall_ratio=%.3f cpu_ratio=%.3f",
        test_case.model_count,
        cache_write_wall_ratio,
        cache_write_cpu_ratio,
    )
    assert cache_write_cpu_ratio <= test_case.expected_max_cache_write_cpu_overhead_ratio
    assert cache_write_wall_ratio <= test_case.expected_max_cache_write_wall_overhead_ratio
    for measurement in (
        result.warm,
        result.after_leaf_edit,
        result.after_macro_edit,
        result.after_project_config_edit,
    ):
        assert measurement.elapsed_seconds < warm_budget
    for measurement in (result.warm, result.after_leaf_edit, result.after_macro_edit):
        assert (
            measurement.elapsed_seconds / result.cold.elapsed_seconds
            <= test_case.expected_max_warm_to_cold_ratio
        )
    assert (
        result.after_project_config_edit.elapsed_seconds / result.cold.elapsed_seconds
        <= _MAX_AFTER_PROJECT_REWRITE_TO_COLD_RATIO
    )
    for measurement in (result.leaf_edit, result.macro_edit):
        assert measurement.elapsed_seconds < edit_budget
        assert (
            measurement.elapsed_seconds / result.cold.elapsed_seconds
            <= test_case.expected_max_edit_to_cold_ratio
        )
    assert result.project_config_edit.elapsed_seconds < project_config_edit_budget
    assert result.cache_bytes < test_case.expected_max_cache_bytes

    assert result.cache_disabled.semantic_fingerprint == test_case.expected_cold_fingerprint
    cold_timings: dict[str, int] = cast(
        dict[str, int], result.cache_disabled.payload["compile_timings"]
    )
    assert (cold_timings["rule_cache_misses"] > 0) is not test_case.compiler_only
    assert result.cold.semantic_fingerprint == test_case.expected_cold_fingerprint
    assert result.warm.semantic_fingerprint == test_case.expected_cold_fingerprint
    assert result.leaf_edit.semantic_fingerprint == test_case.expected_leaf_edit_fingerprint
    assert result.after_leaf_edit.semantic_fingerprint == test_case.expected_leaf_edit_fingerprint
    assert result.macro_edit.semantic_fingerprint == test_case.expected_macro_edit_fingerprint
    assert result.after_macro_edit.semantic_fingerprint == test_case.expected_macro_edit_fingerprint
    assert (
        result.project_config_edit.semantic_fingerprint
        == test_case.expected_project_config_fingerprint
    )
    assert (
        result.after_project_config_edit.semantic_fingerprint
        == test_case.expected_project_config_fingerprint
    )

    assert fresh_process_compile_cache_metrics(result.cache_disabled) == (
        0,
        0,
        0,
        test_case.model_count,
    )
    assert fresh_process_compile_cache_metrics(result.cold) == (0, 0, test_case.model_count, 0)
    assert fresh_process_compile_cache_metrics(result.warm) == (0, test_case.model_count, 0, 0)
    assert fresh_process_compile_cache_metrics(result.leaf_edit) == (
        0,
        test_case.model_count - 1,
        1,
        0,
    )
    assert_complete_compile_cache_hit(
        measurement=result.after_leaf_edit,
        model_count=test_case.model_count,
    )
    macro_batch_hits, macro_entry_hits, macro_misses, macro_bypasses = (
        fresh_process_compile_cache_metrics(result.macro_edit)
    )
    assert macro_batch_hits + macro_entry_hits + macro_misses == test_case.model_count
    assert (macro_batch_hits, macro_entry_hits > 0) == (0, True)
    assert macro_misses == test_case.expected_macro_edit_misses
    assert macro_bypasses == 0
    assert_complete_compile_cache_hit(
        measurement=result.after_macro_edit,
        model_count=test_case.model_count,
    )
    config_batch_hits, config_entry_hits, config_misses, config_bypasses = (
        fresh_process_compile_cache_metrics(result.project_config_edit)
    )
    assert config_batch_hits + config_entry_hits + config_misses == test_case.model_count
    assert config_misses > 0
    assert config_bypasses == 0
    assert_complete_compile_cache_hit(
        measurement=result.after_project_config_edit,
        model_count=test_case.model_count,
    )
