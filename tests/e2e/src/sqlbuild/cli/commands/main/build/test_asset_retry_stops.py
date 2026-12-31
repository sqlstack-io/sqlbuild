"""Real-CLI coverage of an asset retry that a stopped build ends during its wait."""

from __future__ import annotations

import os
import signal
import subprocess
import sys
import time
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    StoppedAssetRetryE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project

_EXPORT: Path = Path("benchmarks/duckshop/edge_cases/orchestration/backoff_stopped_export.py")
# The build waits up to 15 seconds for a stopped asset, longer than the asset's 4-second wait.
_LIMITS: str = '\n[targets.dev.execution_limits]\ncancel_grace = "15s"\n'


@pytest.mark.parametrize(
    "test_case",
    [
        StoppedAssetRetryE2ETestCase(
            description="Ctrl+C during the wait",
            limits=_LIMITS,
            interrupt=True,
            expected_exit_code=130,
            expected_output="interrupted (Ctrl+C)",
        ),
        StoppedAssetRetryE2ETestCase(
            description="the build's max_duration passing during the wait",
            limits=_LIMITS + 'max_duration = "4s"\n',
            interrupt=False,
            expected_exit_code=1,
            expected_output="max_duration",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_asset_waiting_to_retry_when_the_build_stops_then_it_is_never_called_again(
    test_case: StoppedAssetRetryE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="backoff_export",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "backoff_export"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
                '[targets.dev.connection]\ndatabase = "warehouse.duckdb"\n' + test_case.limits
            ),
            "python/nodes/exports/backoff_stopped_export/asset.py": _EXPORT.read_text(),
        },
    )
    calls: Path = tmp_path / "calls"
    process: subprocess.Popen[str] = subprocess.Popen(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--no-color",
            "--project-dir",
            str(project_dir),
            "build",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env={**os.environ, "BACKOFF_EXPORT_DIR": str(tmp_path)},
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
