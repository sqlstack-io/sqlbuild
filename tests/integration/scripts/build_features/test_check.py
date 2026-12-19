"""Run the build feature alignment check with Cargo over real workspaces."""

import os
import shutil
import time
from pathlib import Path

import pytest

from scripts.build_features.main.check import run_build_features_check
from tests.integration.scripts.build_features._test_types import (
    BuildFeaturesTestCase,
    RepositoryBuildFeaturesTestCase,
    StalledCargoTestCase,
)
from tests.integration.scripts.build_features.helpers import write_workspace

needs_cargo: pytest.MarkDecorator = pytest.mark.skipif(
    shutil.which("cargo") is None, reason="Cargo is not installed"
)


@needs_cargo
@pytest.mark.parametrize(
    "test_case",
    [
        BuildFeaturesTestCase(
            description="both builds resolve the shared crates identically",
            extension_shared_features=(),
            extension_host_features=(),
            expected_exit_code=0,
            expected_drift=(),
        ),
        BuildFeaturesTestCase(
            description="the extension enables a feature of a shared target crate",
            extension_shared_features=("extra",),
            extension_host_features=(),
            expected_exit_code=1,
            expected_drift=(
                "x86_64-unknown-linux-gnu target shared v0.1.0: sqb (none), extension extra",
            ),
        ),
        BuildFeaturesTestCase(
            description="the extension enables a feature of a crate a shared proc-macro uses",
            extension_shared_features=(),
            extension_host_features=("more",),
            expected_exit_code=1,
            expected_drift=(
                "x86_64-unknown-linux-gnu host helper v0.1.0: sqb (none), extension more",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_workspace_when_checking_build_features_then_reports_crates_compiled_twice(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
    test_case: BuildFeaturesTestCase,
) -> None:
    write_workspace(tmp_path, test_case)
    monkeypatch.setenv("CARGO_TERM_COLOR", "always")

    exit_code: int = run_build_features_check(["--root", str(tmp_path)])

    errors: str = capsys.readouterr().err
    assert exit_code == test_case.expected_exit_code
    for drift in test_case.expected_drift:
        assert f"- {drift}" in errors


@needs_cargo
@pytest.mark.parametrize(
    "test_case",
    [
        RepositoryBuildFeaturesTestCase(
            description="the repository sqb and extension builds share every common crate",
            expected_exit_code=0,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_repository_when_checking_build_features_then_builds_share_crates(
    test_case: RepositoryBuildFeaturesTestCase,
) -> None:
    repository: Path = Path(__file__).resolve().parents[4]

    assert run_build_features_check(["--root", str(repository)]) == test_case.expected_exit_code


@pytest.mark.parametrize(
    "test_case",
    [
        StalledCargoTestCase(
            description="a cargo stuck on the package cache lock fails within the bound",
            cargo_stderr="Blocking waiting for file lock on package cache",
            cargo_timeout_seconds=5.0,
            max_wall_seconds=30.0,
            expected_exit_code=1,
            expected_errors=(
                "did not finish within 5s and was stopped",
                "Cargo's stderr:\nBlocking waiting for file lock on package cache\n",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_stalled_cargo_when_checking_build_features_then_fails_with_its_stderr(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
    test_case: StalledCargoTestCase,
) -> None:
    bin_dir: Path = tmp_path / "bin"
    bin_dir.mkdir()
    cargo: Path = bin_dir / "cargo"
    cargo.write_text(
        f"#!/bin/sh\necho $$ > \"$0.pid\"\necho '{test_case.cargo_stderr}' >&2\nexec sleep 600\n",
        encoding="utf-8",
    )
    cargo.chmod(0o755)
    monkeypatch.setenv("PATH", f"{bin_dir}:/usr/bin:/bin")
    started: float = time.monotonic()

    exit_code: int = run_build_features_check(
        ["--root", str(tmp_path), "--cargo-timeout", str(test_case.cargo_timeout_seconds)]
    )

    errors: str = capsys.readouterr().err
    assert time.monotonic() - started < test_case.max_wall_seconds
    assert exit_code == test_case.expected_exit_code
    for expected in test_case.expected_errors:
        assert expected in errors
    with pytest.raises(ProcessLookupError):
        os.kill(int((bin_dir / "cargo.pid").read_text()), 0)
