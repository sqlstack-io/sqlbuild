"""Fresh-process warm and edit budgets for structurally diverse all-rules SQL.

The test suite disables whole-project compile reuse, so every compile here, warm ones included,
runs the compiler and measures the per-model analysis and Rule caches. Each warm and edit compile is
bounded as a fraction of a full compile of the same project timed in the same job, so a slower
runner slows both sides and only a slower cached path fails. CPU time is the tight bound: the
cached path runs on fewer cores than a full compile, so its wall ratio varies with the runner's
core speed while its CPU ratio does not.
"""

import logging
from pathlib import Path
from typing import cast

import pytest

from scripts.cold_compile_performance._helpers.varied_benchmark import (
    run_varied_cache_benchmark,
)
from scripts.cold_compile_performance._helpers.varied_statistics import varied_project_statistics
from scripts.cold_compile_performance.main.assert_required_cgroup_memory_limit import (
    assert_required_cgroup_memory_limit,
)
from scripts.cold_compile_performance.models import VariedProjectStatistics
from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import VariedCompileCacheTestCase
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import (
    FreshProcessCompileBenchmarkResult,
    fresh_process_compile_cache_metrics,
)

_LOGGER: logging.Logger = logging.getLogger(__name__)
_EDITS: tuple[str, ...] = ("leaf", "shared", "macro")


@pytest.mark.performance
@pytest.mark.cache_compile_performance
@pytest.mark.parametrize(
    "test_case",
    (
        VariedCompileCacheTestCase(
            "models_1000_varied_shared_graph",
            1000,
            9.0,
            0.52,
            0.33,
            832 * 1024**2,
            950,
            900,
            40,
            60,
            150,
            400,
            150,
            250,
            (
                "23262f81eeba3de1400abe1f060a20db6f43aa2d5c5f9d8e157fbb35562f7f8a",
                "086526259848acff6cc8bc90056dca8117ed855f4fca789cd56a879d6e7c5005",
                "9ae2ff1992ad3ec86d8b9796809f69acc064b917f84779603a5abf2f4a3d071b",
                "4ef663cae4bad184060d9d04872a0cc4744a928317794f4e3ea46eac51a286ab",
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_varied_shared_graph_when_compiling_warm_and_edits_then_budgets_and_oracles_hold(
    test_case: VariedCompileCacheTestCase,
    tmp_path: Path,
) -> None:
    assert_required_cgroup_memory_limit()
    measurements: dict[str, FreshProcessCompileBenchmarkResult] = run_varied_cache_benchmark(
        project_dir=tmp_path / "varied_orders",
        test_case=test_case,
    )
    statistics: VariedProjectStatistics = varied_project_statistics(measurements["cold"].payload)
    _LOGGER.info("varied project structure: %s", statistics)
    assert statistics.model_count == test_case.model_count
    assert statistics.distinct_operator_shapes >= test_case.expected_min_operator_shapes
    assert statistics.largest_component >= test_case.expected_min_component
    assert test_case.expected_min_depth <= statistics.maximum_depth <= test_case.expected_max_depth
    assert test_case.expected_min_leaves <= statistics.leaf_models <= test_case.expected_max_leaves
    assert statistics.array_models >= test_case.expected_min_array_models
    assert statistics.window_models >= test_case.expected_min_window_models
    for label, result in measurements.items():
        _LOGGER.info(
            "varied cache path=%s wall=%.3fs peak_rss_bytes=%d fingerprint=%s metrics=%s",
            label,
            result.elapsed_seconds,
            result.peak_rss_bytes,
            result.semantic_fingerprint,
            fresh_process_compile_cache_metrics(result),
        )
        assert result.payload["diagnostics"] == []
        assert result.payload["has_errors"] is False
        assert result.peak_rss_bytes < test_case.expected_max_rss_bytes
    assert measurements["cold"].semantic_fingerprint == measurements["warm"].semantic_fingerprint
    assert measurements["cold"].elapsed_seconds < test_case.expected_cold_max_seconds
    assert fresh_process_compile_cache_metrics(measurements["cold"]) == (
        0,
        0,
        test_case.model_count,
        0,
    )
    cold_timings: dict[str, int] = cast(
        dict[str, int], measurements["cold"].payload["compile_timings"]
    )
    assert cold_timings["rule_cache_hits"] == 0
    assert (
        tuple(
            measurements[label].semantic_fingerprint
            for label in ("cold", "leaf", "shared", "macro")
        )
        == test_case.expected_fingerprints
    )
    for label in ("warm", "after_leaf", "after_shared", "after_macro"):
        batch_hits, entry_hits, misses, bypasses = fresh_process_compile_cache_metrics(
            measurements[label]
        )
        assert batch_hits + entry_hits == test_case.model_count
        assert misses == bypasses == 0
        timings: dict[str, int] = cast(
            dict[str, int], measurements[label].payload["compile_timings"]
        )
        assert timings["rule_cache_misses"] == 0
        assert timings["rule_cache_hits"] > 0
    for label in _EDITS:
        result: FreshProcessCompileBenchmarkResult = measurements[label]
        assert result.semantic_fingerprint == measurements[f"after_{label}"].semantic_fingerprint
        assert result.semantic_fingerprint == measurements[f"oracle_{label}"].semantic_fingerprint
        batch_hits, entry_hits, misses, bypasses = fresh_process_compile_cache_metrics(result)
        assert 0 < misses < test_case.model_count
        assert batch_hits + entry_hits + misses == test_case.model_count
        assert bypasses == 0
        assert fresh_process_compile_cache_metrics(measurements[f"oracle_{label}"]) == (
            0,
            0,
            0,
            test_case.model_count,
        )
        oracle_timings: dict[str, int] = cast(
            dict[str, int], measurements[f"oracle_{label}"].payload["compile_timings"]
        )
        assert oracle_timings["rule_cache_hits"] == 0
    # Timing comes last, so a wrong result fails as such. Each cached compile is compared with the
    # full compile of the same project state: cold for warm, and each edit's uncached oracle for
    # the edit and the compile after it.
    full_compiles: dict[str, str] = {
        "warm": "cold",
        "leaf": "oracle_leaf",
        "after_leaf": "oracle_leaf",
        "shared": "oracle_shared",
        "after_shared": "oracle_shared",
        "macro": "oracle_macro",
        "after_macro": "oracle_macro",
    }
    for label, full in full_compiles.items():
        wall_ratio: float = measurements[label].elapsed_seconds / measurements[full].elapsed_seconds
        cpu_ratio: float = measurements[label].cpu_seconds / measurements[full].cpu_seconds
        _LOGGER.info(
            "varied cache path=%s against=%s wall_ratio=%.3f cpu_ratio=%.3f",
            label,
            full,
            wall_ratio,
            cpu_ratio,
        )
        assert wall_ratio < test_case.expected_max_cached_wall_ratio
        assert cpu_ratio < test_case.expected_max_cached_cpu_ratio
    # The oracles are the denominators above, so they get the cold compile's own budget.
    for label in _EDITS:
        assert measurements[f"oracle_{label}"].elapsed_seconds < test_case.expected_cold_max_seconds


if __name__ == "__main__":
    raise SystemExit(pytest.main([__file__, "-n", "auto", "--dist", "loadfile"]))
