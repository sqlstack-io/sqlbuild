"""Real CLI coverage for builds that share one project directory and start together."""

from pathlib import Path

import pytest

from tests.integration.src.sqlbuild.cli.commands.main._test_types import (
    SharedProjectBuildsTestCase,
)
from tests.integration.src.sqlbuild.cli.commands.main.helpers import (
    concurrent_cleanup_round,
    shared_project_files,
)
from tests.integration.src.sqlbuild.compiler.graph.helpers import write_files


@pytest.mark.parametrize(
    "test_case",
    [
        SharedProjectBuildsTestCase(
            description="three builds clean the same stale compiled files together",
            stale_models=300,
            together=("orders", "payments", "refunds"),
            rounds=3,
            expected_exit_codes=(0, 0, 0),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_builds_sharing_a_project_when_they_start_together_then_none_fails_on_cleanup(
    test_case: SharedProjectBuildsTestCase, tmp_path: Path
) -> None:
    project: Path = tmp_path / "project"
    write_files(project_dir=project, files=shared_project_files(test_case))

    exit_codes: list[tuple[int, ...]] = [
        concurrent_cleanup_round(project, test_case) for _ in range(test_case.rounds)
    ]

    assert exit_codes == [test_case.expected_exit_codes] * test_case.rounds, test_case.description
