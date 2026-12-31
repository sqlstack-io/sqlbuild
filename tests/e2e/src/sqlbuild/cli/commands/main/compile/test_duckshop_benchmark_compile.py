"""E2E guard that the DuckShop benchmark project compiles cleanly with this checkout's sqlbuild."""

from __future__ import annotations

import json
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest

from sqlbuild._native import COMPILE_REUSE_DISABLE_ENV_VAR
from sqlbuild.executor.local.constants import SQLBABEL_PANIC_CATEGORY
from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    BenchmarkCoreCopyCompileTestCase,
    BenchmarkDeltaCompileTestCase,
    BenchmarkDuckDBPortTestCase,
    BenchmarkProjectCompileTestCase,
    BenchmarkProjectTestPlanTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import REPO_ROOT, run_sqb

_LOCAL_ONLY_PATHS: tuple[str, ...] = (
    "target",
    "logs",
    ".sqlbuild",
    "sqlbuild_local.toml",
    "__pycache__",
)


@pytest.mark.parametrize(
    "test_case",
    [
        BenchmarkProjectCompileTestCase(
            description="duckshop",
            project_dir=REPO_ROOT / "benchmarks" / "duckshop" / "project",
            expected_errors=0,
            expected_warnings=0,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_benchmark_project_when_compiling_then_reports_no_errors_or_warnings(
    test_case: BenchmarkProjectCompileTestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / test_case.description
    shutil.copytree(
        test_case.project_dir,
        project_dir,
        ignore=shutil.ignore_patterns(*_LOCAL_ONLY_PATHS),
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile", "--json"),
        project_dir=project_dir,
    )

    assert result.returncode == 0, result.stdout + result.stderr
    report: dict[str, Any] = json.loads(result.stdout)
    summary: dict[str, int] = report["summary"]
    diagnostics: list[dict[str, Any]] = report["diagnostics"]
    assert summary["errors"] == test_case.expected_errors, diagnostics
    assert summary["warnings"] == test_case.expected_warnings, diagnostics
    assert summary["models"] > 0
    assert summary["tests"] > 0


@pytest.mark.parametrize(
    "test_case",
    [
        BenchmarkDeltaCompileTestCase(
            description="duckshop",
            project_dir=REPO_ROOT / "benchmarks" / "duckshop" / "project",
            model_path="sql/models/marts/orders/rpt_daily_sales_by_region.sql",
            old_text="'UNKNOWN'",
            new_text="'UNKNOWN_REGION'",
            expected_full_compile_reason=None,
            expected_stderr_line="Compiled 1 changed file(s) against the previous compile",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_benchmark_project_when_one_model_body_changes_then_compiles_only_the_change(
    test_case: BenchmarkDeltaCompileTestCase, tmp_path: Path
) -> None:
    """Every full compile names its reason; an ordinary edit to one model must not need one."""
    project_dir: Path = tmp_path / test_case.description
    shutil.copytree(
        test_case.project_dir,
        project_dir,
        ignore=shutil.ignore_patterns(*_LOCAL_ONLY_PATHS),
    )
    reuse: dict[str, str] = {COMPILE_REUSE_DISABLE_ENV_VAR: "0"}
    stored: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile", "--json"), project_dir=project_dir, env=reuse
    )
    assert stored.returncode == 0, stored.stdout + stored.stderr
    model: Path = project_dir / test_case.model_path
    text: str = model.read_text()
    assert test_case.old_text in text
    _ = model.write_text(text.replace(test_case.old_text, test_case.new_text))

    edited: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile", "--json"), project_dir=project_dir, env=reuse
    )

    assert edited.returncode == 0, edited.stdout + edited.stderr
    reason: object = json.loads(edited.stdout)["full_compile_reason"]
    assert reason == test_case.expected_full_compile_reason, edited.stderr
    assert test_case.expected_stderr_line in edited.stderr, edited.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        BenchmarkProjectTestPlanTestCase(
            description="duckshop inspected",
            project_dir=REPO_ROOT / "benchmarks" / "duckshop" / "project",
            command=("test", "--inspect"),
            expected_exit_code=0,
            expected_summary_pattern=r"^Test plan inspection complete: \d+ selected, 0 errors\.$",
        ),
        BenchmarkProjectTestPlanTestCase(
            description="duckshop run locally",
            project_dir=REPO_ROOT / "benchmarks" / "duckshop" / "project",
            command=("test", "--sql", "--run-on", "local"),
            expected_exit_code=2,
            expected_summary_pattern=r"^\d+ passed \u00b7 \d+ couldn't run locally \u00b7 0 failed ",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_benchmark_project_when_planning_or_running_unit_tests_locally_then_sqlbabel_converts_each(
    test_case: BenchmarkProjectTestPlanTestCase, tmp_path: Path
) -> None:
    """Mock fixtures are checked against declared columns only when tests are planned, and the
    project's varied Snowflake SQL is a guard that SQLBabel neither panics nor converts wrongly."""
    project_dir: Path = tmp_path / test_case.description
    shutil.copytree(
        test_case.project_dir,
        project_dir,
        ignore=shutil.ignore_patterns(*_LOCAL_ONLY_PATHS),
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command),
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert re.search(test_case.expected_summary_pattern, result.stdout, re.MULTILINE), result.stdout
    assert SQLBABEL_PANIC_CATEGORY not in result.stdout, result.stdout


@pytest.mark.parametrize(
    "test_case",
    [
        BenchmarkCoreCopyCompileTestCase(
            description="duckshop_core",
            copy_script=REPO_ROOT / "benchmarks" / "duckshop" / "scripts" / "core_project.py",
            expected_absent_folder="/edge_cases/",
            expected_errors=0,
            expected_warnings=0,
            expected_compiled_checksum=(
                "c98369f0e189714e597aad85483ff53f67bd7334a2d1f6143dd2cc310737c496"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_benchmark_core_copy_when_compiling_then_leaves_out_the_excluded_area(
    test_case: BenchmarkCoreCopyCompileTestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / test_case.description
    copied: subprocess.CompletedProcess[str] = subprocess.run(
        [sys.executable, str(test_case.copy_script), str(project_dir)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert copied.returncode == 0, copied.stdout + copied.stderr

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile", "--json"),
        project_dir=project_dir,
    )

    assert result.returncode == 0, result.stdout + result.stderr
    report: dict[str, Any] = json.loads(result.stdout)
    assert report["summary"]["errors"] == test_case.expected_errors, report["diagnostics"]
    assert report["summary"]["warnings"] == test_case.expected_warnings, report["diagnostics"]
    model_paths: str = "\n".join(model["relative_path"] for model in report["resources"]["models"])
    assert model_paths
    assert test_case.expected_absent_folder not in model_paths
    checksum: subprocess.CompletedProcess[str] = subprocess.run(
        [sys.executable, str(test_case.copy_script), "--checksum", str(project_dir)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert checksum.returncode == 0, checksum.stdout + checksum.stderr
    assert checksum.stdout.strip() == test_case.expected_compiled_checksum


@pytest.mark.parametrize(
    "test_case",
    [
        BenchmarkDuckDBPortTestCase(
            description="duckshop_duckdb",
            port_script=REPO_ROOT / "benchmarks" / "duckshop" / "scripts" / "duckdb_project.py",
            expected_final_line_prefix="\u2713 Completed",
            expected_final_line_fragment=" FAIL=0 ",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_duckdb_port_when_building_then_every_model_loads_builds_and_passes(
    test_case: BenchmarkDuckDBPortTestCase, tmp_path: Path
) -> None:
    """The DuckDB copy is the demonstration project, so it must compile and build end to end."""
    project_dir: Path = tmp_path / test_case.description
    ported: subprocess.CompletedProcess[str] = subprocess.run(
        ["uv", "run", "-q", "--script", str(test_case.port_script), str(project_dir)],
        capture_output=True,
        text=True,
        check=False,
    )
    assert ported.returncode == 0, ported.stdout + ported.stderr

    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile", "--json"),
        project_dir=project_dir,
    )
    assert compiled.returncode == 0, compiled.stdout + compiled.stderr
    report: dict[str, Any] = json.loads(compiled.stdout)
    assert report["summary"]["errors"] == 0, report["diagnostics"]
    assert report["summary"]["models"] > 0

    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )
    assert built.returncode == 0, built.stdout + built.stderr
    final_line: str = built.stdout.strip().splitlines()[-1]
    assert final_line.startswith(test_case.expected_final_line_prefix), built.stdout[-4000:]
    assert test_case.expected_final_line_fragment in final_line, built.stdout[-4000:]
