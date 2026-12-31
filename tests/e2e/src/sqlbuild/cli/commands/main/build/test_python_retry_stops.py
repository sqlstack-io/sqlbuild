"""Real-CLI coverage of an asset or check retry that a stopped build ends during its wait."""

from __future__ import annotations

import os
import signal
import subprocess
import sys
import time
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import StoppedRetryE2ETestCase
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project
from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import duckshop_orchestration

_EDGE_CASES: Path = Path("benchmarks/duckshop/edge_cases/orchestration")
# The build waits up to 15 seconds for a stopped step, longer than the step's 4-second wait.
_LIMITS: str = '\n[targets.dev.execution_limits]\ncancel_grace = "15s"\n'
_DEADLINE: str = _LIMITS + 'max_duration = "4s"\n'


def _project_files(node: str, limits: str) -> tuple[dict[str, str], tuple[str, ...], str]:
    """The project, the build command and the file counting calls: an asset retrying itself, or a
    check failing on every run of a job whose `[retry]` waits 4 seconds."""
    project: str = (
        'name = "backoff_export"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
        '[targets.dev.connection]\ndatabase = "warehouse.duckdb"\n' + limits
    )
    if node == "asset":
        return (
            {
                "sqlbuild_project.toml": project,
                "python/nodes/exports/backoff_stopped_export/asset.py": (
                    _EDGE_CASES / "backoff_stopped_export.py"
                ).read_text(),
            },
            ("build",),
            "calls",
        )
    orchestration: dict[str, str] = duckshop_orchestration("python_job_retry")
    job: str = "orchestration/jobs/flaky_export_job.toml"
    orchestration[job] = orchestration[job].replace("delay_seconds = 0", "delay_seconds = 4")
    return (
        {
            "sqlbuild_project.toml": project,
            "python/nodes/exports/flaky_export/asset.py": (
                _EDGE_CASES / "flaky_export_asset.py"
            ).read_text(),
            "python/nodes/exports/flaky_export/checks.py": (
                _EDGE_CASES / "flaky_export_checks.py"
            ).read_text(),
            **orchestration,
        },
        ("build", "--select", "job:flaky_export_job"),
        "check_runs",
    )


@pytest.mark.parametrize(
    "test_case",
    [
        StoppedRetryE2ETestCase(
            description="Ctrl+C during an asset's wait",
            node="asset",
            limits=_LIMITS,
            interrupt=True,
            expected_exit_code=130,
            expected_output="interrupted (Ctrl+C)",
        ),
        StoppedRetryE2ETestCase(
            description="the build's max_duration passing during an asset's wait",
            node="asset",
            limits=_DEADLINE,
            interrupt=False,
            expected_exit_code=1,
            expected_output="max_duration",
        ),
        StoppedRetryE2ETestCase(
            description="the build's max_duration passing during a check's wait",
            node="check",
            limits=_DEADLINE,
            interrupt=False,
            expected_exit_code=1,
            expected_output="max_duration",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_step_waiting_to_retry_when_the_build_stops_then_it_is_never_called_again(
    test_case: StoppedRetryE2ETestCase, tmp_path: Path
) -> None:
    files, command, counted = _project_files(test_case.node, test_case.limits)
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="backoff_export", repo_files=files
    )
    for name, value in (("asset_failures", "0"), ("check_failures", "5"), ("check_mode", "raise")):
        (tmp_path / name).write_text(value)
    calls: Path = tmp_path / counted
    process: subprocess.Popen[str] = subprocess.Popen(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--no-color",
            "--project-dir",
            str(project_dir),
            *command,
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env={**os.environ, "BACKOFF_EXPORT_DIR": str(tmp_path), "FLAKY_EXPORT_DIR": str(tmp_path)},
    )
    if test_case.interrupt:
        while not calls.exists() and process.poll() is None:
            time.sleep(0.1)
        time.sleep(1.0)
        process.send_signal(signal.SIGINT)
    stdout, stderr = process.communicate(timeout=120)

    output: str = stdout + stderr
    assert (process.returncode, calls.read_text()) == (test_case.expected_exit_code, "1"), output
    assert test_case.expected_output in output, output
