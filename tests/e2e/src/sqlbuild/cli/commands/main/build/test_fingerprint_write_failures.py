"""E2E tests for builds whose fingerprint writes fail after the relation is built."""

from __future__ import annotations

from pathlib import Path
from subprocess import CompletedProcess

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    FingerprintWriteFailureE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    assert_fingerprint_failure_then_rerun,
    fingerprint_failure_project_files,
    run_rejected_fingerprint_builds,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        FingerprintWriteFailureE2ETestCase(
            description="first build leaves no fingerprint",
            setup_command=("--no-color", "compile"),
            failure_version=1,
            expected_order_ids=[(1,)],
        ),
        FingerprintWriteFailureE2ETestCase(
            description="changed build leaves the previous fingerprint",
            setup_command=("--no-color", "build"),
            failure_version=2,
            expected_order_ids=[(2,)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_refused_fingerprint_writes_when_building_then_nodes_fail_and_next_changed_build_reruns(
    tmp_path: Path,
    test_case: FingerprintWriteFailureE2ETestCase,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="fingerprint_orders",
        repo_files=fingerprint_failure_project_files(version=1),
    )
    setup: CompletedProcess[str] = run_sqb(command=test_case.setup_command, project_dir=project_dir)
    prepare_inline_project(
        tmp_path=tmp_path,
        project_name="fingerprint_orders",
        repo_files=fingerprint_failure_project_files(version=test_case.failure_version),
    )

    builds: tuple[CompletedProcess[str], CompletedProcess[str], CompletedProcess[str]] = (
        run_rejected_fingerprint_builds(project_dir=project_dir)
    )

    assert setup.returncode == 0, setup.stdout + setup.stderr
    assert_fingerprint_failure_then_rerun(
        project_dir=project_dir, builds=builds, expected_order_ids=test_case.expected_order_ids
    )
