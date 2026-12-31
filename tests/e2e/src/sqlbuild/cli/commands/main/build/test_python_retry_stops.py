"""Real-CLI coverage of an asset or check retry that a stopped build ends during its wait."""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import StoppedRetryE2ETestCase
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    asset_retry_project,
    check_retry_project,
    interrupt_after_first_call,
    let_build_run,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project

# The build waits up to 15 seconds for a stopped step, longer than the step's 4-second wait.
_LIMITS: str = '\n[targets.dev.execution_limits]\ncancel_grace = "15s"\n'
_DEADLINE: str = _LIMITS + 'max_duration = "4s"\n'


@pytest.mark.parametrize(
    "test_case",
    [
        StoppedRetryE2ETestCase(
            description="Ctrl+C during an asset's wait",
            project=asset_retry_project,
            limits=_LIMITS,
            stop=interrupt_after_first_call,
            expected_exit_code=130,
            expected_output="interrupted (Ctrl+C)",
        ),
        StoppedRetryE2ETestCase(
            description="the build's max_duration passing during an asset's wait",
            project=asset_retry_project,
            limits=_DEADLINE,
            stop=let_build_run,
            expected_exit_code=1,
            expected_output="max_duration",
        ),
        StoppedRetryE2ETestCase(
            description="the build's max_duration passing during a check's wait",
            project=check_retry_project,
            limits=_DEADLINE,
            stop=let_build_run,
            expected_exit_code=1,
            expected_output="max_duration",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_step_waiting_to_retry_when_the_build_stops_then_it_is_never_called_again(
    test_case: StoppedRetryE2ETestCase, tmp_path: Path
) -> None:
    files, command, counted = test_case.project(test_case.limits)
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
    test_case.stop(process, calls)
    stdout, stderr = process.communicate(timeout=120)

    output: str = stdout + stderr
    assert (process.returncode, calls.read_text()) == (test_case.expected_exit_code, "1"), output
    assert test_case.expected_output in output, output
