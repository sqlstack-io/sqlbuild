"""Compare Heavy cache scenarios with the cold compile that populated their cache."""

import shutil
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import cast

from scripts.compile_performance_ratio.constants import (
    COLD_MODE,
    HEAVY_GENERATOR,
    HEAVY_KIND,
    HEAVY_LIMITS,
    ONE_EDIT,
    PERCENT_EDIT,
    RANK_CUTOFF,
    SQL_PART,
    UNCHANGED,
)
from scripts.compile_performance_ratio.exceptions import CompileComparisonError
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import (
    FreshProcessCompileBenchmarkResult,
    _run_fresh_process_compile_benchmark,
)


def edit_sets(project: Path) -> dict[str, list[tuple[Path, str, str]]]:
    """Change rank cutoffs and line counts, never comments or declarations."""
    models: Path = project / "sql/models"
    short: list[tuple[Path, str, str]] = [
        (path, RANK_CUTOFF, " <= 101\n")
        for path in sorted((models / "marts").rglob("*.sql"))
        if RANK_CUTOFF in path.read_text()
    ]
    planning: list[Path] = sorted((models / "intermediate/planning").rglob("int_planning_*.sql"))
    long: list[tuple[Path, str, str]] = [(path, " < 500\n", " < 501\n") for path in planning[::101]]
    count: int = round((10840 + len(planning)) / 100)
    if len(short) < 1 + count - len(long):
        raise CompileComparisonError("Not enough rank cutoffs for the Heavy edit scenarios")
    return {ONE_EDIT: short[:1], PERCENT_EDIT: short[1 : 1 + count - len(long)] + long}


def measure(*, project: Path, mode: str, models: int) -> FreshProcessCompileBenchmarkResult:
    print(f"Heavy: {mode}", flush=True)
    run: FreshProcessCompileBenchmarkResult = _run_fresh_process_compile_benchmark(
        project_dir=project,
        label=mode,
        expected_max_wall_seconds=600,
        compile_args=(),
        retained_payload_keys=("summary", "compile_timings", "full_compile_reason"),
    )
    summary: dict[str, int] = cast(dict[str, int], run.payload["summary"])
    timings: dict[str, int] = cast(dict[str, int], run.payload["compile_timings"])
    if (
        not isinstance(summary, dict)
        or summary["models"] != models
        or summary["warnings"]
        or summary["errors"]
    ):
        raise CompileComparisonError(f"Unexpected Heavy summary: {summary}")
    if not isinstance(timings, dict):
        raise CompileComparisonError("Missing compile timings")
    if mode == UNCHANGED and timings.get("project_reuse_hits") != 1:
        raise CompileComparisonError("Unchanged compile missed project reuse")
    if mode in (ONE_EDIT, PERCENT_EDIT) and (
        run.payload["full_compile_reason"] or timings.get("project_reuse_hits") != 0
    ):
        raise CompileComparisonError(
            f"{mode} did not run a delta: {run.payload['full_compile_reason']}"
        )
    return run


def heavy_samples(
    *, rounds: int, parts: list[str] | None
) -> dict[str, list[FreshProcessCompileBenchmarkResult]]:
    options: list[str] = ["--parts", *parts] if parts else []
    models: int = 12040 if not parts or SQL_PART in parts else 10840
    samples: dict[str, list[FreshProcessCompileBenchmarkResult]] = {
        m: [] for m in (COLD_MODE, *HEAVY_LIMITS)
    }
    with tempfile.TemporaryDirectory(prefix="heavy-") as root:
        project: Path = Path(root) / "project"
        subprocess.run(
            [
                sys.executable,
                str(HEAVY_GENERATOR),
                "--profile",
                HEAVY_KIND,
                "--out",
                str(project),
                *options,
            ],
            check=True,
        )
        edits: dict[str, list[tuple[Path, str, str]]] = edit_sets(project)
        originals: dict[Path, str] = {}
        for changes in edits.values():
            originals.update({path: path.read_text() for path, _, _ in changes})
        for _ in range(rounds):
            shutil.rmtree(project / "target")
            previous = ""
            for mode, runs in samples.items():
                for path, old, new in edits.get(mode, []):
                    source: str = originals[path]
                    if old not in source:
                        raise CompileComparisonError(f"Missing edit target in {path}")
                    path.write_text(source.replace(old, new, 1))
                run: FreshProcessCompileBenchmarkResult = measure(
                    project=project, mode=mode, models=models
                )
                if (
                    mode == UNCHANGED
                    and run.semantic_fingerprint != samples[COLD_MODE][-1].semantic_fingerprint
                ):
                    raise CompileComparisonError("Unchanged output differs from cold")
                if mode in edits and run.semantic_fingerprint == previous:
                    raise CompileComparisonError(f"{mode} edit left compiled output unchanged")
                runs.append(run)
                previous = run.semantic_fingerprint
            for path, source in originals.items():
                path.write_text(source)
    return samples


def report_heavy(
    *, samples: dict[str, list[FreshProcessCompileBenchmarkResult]], enforce: bool
) -> int:
    failed = False
    for mode, runs in samples.items():
        ratio: float = statistics.median(
            r.elapsed_seconds / cold.elapsed_seconds
            for r, cold in zip(runs, samples[COLD_MODE], strict=True)
        )
        wall: float = statistics.median(r.elapsed_seconds for r in runs)
        cpu: float = statistics.median(r.cpu_seconds for r in runs)
        print(f"{mode}: {wall:.2f}s wall, {cpu:.2f}s CPU, {ratio:.3f} of cold")
        if enforce and mode in HEAVY_LIMITS and ratio > HEAVY_LIMITS[mode]:
            print(f"{mode} exceeds {HEAVY_LIMITS[mode]:.3f} of cold", file=sys.stderr)
            failed = True
    return int(failed)
