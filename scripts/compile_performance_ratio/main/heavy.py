"""Compare Heavy cache scenarios with the cold compile that populated their cache."""

import argparse
import shutil
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

from scripts.compile_performance_ratio.exceptions import CompileComparisonError
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import (
    FreshProcessCompileBenchmarkResult,
    _run_fresh_process_compile_benchmark,
)

GENERATOR = Path(__file__).resolve().parents[3] / "benchmarks/duckshop-10k/generate.py"
LIMITS = {"unchanged": 0.065, "one": 0.40, "percent": 0.48}


def edit_sets(project: Path) -> dict[str, list[tuple[Path, str, str]]]:
    """Change rank cutoffs and line counts, never comments or declarations."""
    models = project / "sql/models"
    short = [
        (path, " <= 100\n", " <= 101\n")
        for path in sorted((models / "marts").rglob("*.sql"))
        if " <= 100\n" in path.read_text()
    ]
    planning = sorted((models / "intermediate/planning").rglob("int_planning_*.sql"))
    # Sample across areas and section counts rather than editing a single dependency chain.
    long = [(path, " < 500\n", " < 501\n") for path in planning[::101]]
    count = round((10840 + len(planning)) / 100)
    if len(short) < 1 + count - len(long):
        raise CompileComparisonError("Not enough rank cutoffs for the Heavy edit scenarios")
    return {"one": short[:1], "percent": short[1 : 1 + count - len(long)] + long}


def measure(project: Path, mode: str, models: int) -> FreshProcessCompileBenchmarkResult:
    print(f"Heavy: {mode}", flush=True)
    run = _run_fresh_process_compile_benchmark(
        project_dir=project,
        label=mode,
        expected_max_wall_seconds=600,
        compile_args=(),
        retained_payload_keys=("summary", "compile_timings", "full_compile_reason"),
    )
    summary = run.payload["summary"]
    timings = run.payload["compile_timings"]
    if (
        not isinstance(summary, dict)
        or summary["models"] != models
        or summary["warnings"]
        or summary["errors"]
    ):
        raise CompileComparisonError(f"Unexpected Heavy summary: {summary}")
    if not isinstance(timings, dict):
        raise CompileComparisonError("Missing compile timings")
    if mode == "unchanged" and timings.get("project_reuse_hits") != 1:
        raise CompileComparisonError("Unchanged compile missed project reuse")
    if mode in ("one", "percent") and (
        run.payload["full_compile_reason"] or timings.get("project_reuse_hits") != 0
    ):
        raise CompileComparisonError(
            f"{mode} did not run a delta: {run.payload['full_compile_reason']}"
        )
    return run


def compare_heavy(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--parts", nargs="+")
    args = parser.parse_args(argv)
    if args.runs < 1:
        parser.error("--runs must be positive")
    options = ["--parts", *args.parts] if args.parts else []
    models = 12040 if not args.parts or "sql" in args.parts else 10840
    samples: dict[str, list[FreshProcessCompileBenchmarkResult]] = {
        m: [] for m in ("cold", *LIMITS)
    }
    with tempfile.TemporaryDirectory(prefix="heavy-") as root:
        project = Path(root) / "project"
        subprocess.run(
            [sys.executable, str(GENERATOR), "--profile", "heavy", "--out", str(project), *options],
            check=True,
        )
        edits = edit_sets(project)
        originals = {path: path.read_text() for changes in edits.values() for path, _, _ in changes}
        for _ in range(args.runs):
            shutil.rmtree(project / "target")
            previous = ""
            for mode, runs in samples.items():
                for path, old, new in edits.get(mode, []):
                    source = originals[path]
                    if old not in source:
                        raise CompileComparisonError(f"Missing edit target in {path}")
                    path.write_text(source.replace(old, new, 1))
                run = measure(project, mode, models)
                if (
                    mode == "unchanged"
                    and run.semantic_fingerprint != samples["cold"][-1].semantic_fingerprint
                ):
                    raise CompileComparisonError("Unchanged output differs from cold")
                if mode in edits and run.semantic_fingerprint == previous:
                    raise CompileComparisonError(f"{mode} edit left compiled output unchanged")
                runs.append(run)
                previous = run.semantic_fingerprint
            for path, source in originals.items():
                path.write_text(source)
    failed = False
    for mode, runs in samples.items():
        ratio = statistics.median(
            r.elapsed_seconds / cold.elapsed_seconds
            for r, cold in zip(runs, samples["cold"], strict=True)
        )
        wall = statistics.median(r.elapsed_seconds for r in runs)
        cpu = statistics.median(r.cpu_seconds for r in runs)
        print(f"{mode}: {wall:.2f}s wall, {cpu:.2f}s CPU, {ratio:.3f} of cold")
        if not args.parts and mode in LIMITS and ratio > LIMITS[mode]:
            print(f"{mode} exceeds {LIMITS[mode]:.3f} of cold", file=sys.stderr)
            failed = True
    return int(failed)
