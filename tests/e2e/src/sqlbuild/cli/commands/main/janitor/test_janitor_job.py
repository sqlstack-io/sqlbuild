"""E2E tests for `sqb janitor --job`, which runs a janitor job's own settings."""

from __future__ import annotations

import re
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.janitor._test_types import (
    JanitorJobE2ETestCase,
    JanitorJobRefusalE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.janitor.helpers import (
    EXPIRED_ARCHIVE_NAME,
    list_archive_names,
    prepare_janitor_job_project,
    probe_fingerprint_count,
    snapshot_schema_contents,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb, table_exists

SEEDED_PROBE_FINGERPRINT_COUNT: int = 4
ARCHIVE_NAME_PATTERN: re.Pattern[str] = re.compile(
    r"^_sqb_archive__[0-9]{8}t[0-9]{6}z__(?P<logical_name>.+)$"
)


@pytest.mark.parametrize(
    "test_case",
    [
        JanitorJobE2ETestCase(
            description="the job's target, retention and state history apply",
            janitor_command=("--no-color", "janitor", "--job", "cleanup_job", "--auto-approve"),
            expected_archived_original_names=(),
            expected_kept_names=("orders", "customers"),
            expected_fingerprint_probe_count_after=1,
        ),
        JanitorJobE2ETestCase(
            description="a typed flag overrides the job's setting and keeps the others",
            janitor_command=(
                "--no-color",
                "janitor",
                "--job",
                "cleanup_job",
                "--retention-days",
                "0",
                "--auto-approve",
            ),
            expected_archived_original_names=("customers",),
            expected_kept_names=("orders",),
            expected_fingerprint_probe_count_after=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_janitor_job_when_running_janitor_with_job_then_its_settings_apply(
    test_case: JanitorJobE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_janitor_job_project(
        tmp_path=tmp_path, project_name="janitor_job_settings"
    )
    db_path: Path = project_dir / "janitor.duckdb"
    dev_before: tuple[object, ...] = snapshot_schema_contents(db_path=db_path, schemas=("dev",))

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.janitor_command, project_dir=project_dir
    )

    assert result.returncode == 0, result.stdout + result.stderr
    assert "Janitor preview  prod" in result.stdout
    assert not table_exists(db_path=db_path, schema="prod", table_name=EXPIRED_ARCHIVE_NAME)
    for name in test_case.expected_kept_names:
        assert table_exists(db_path=db_path, schema="prod", table_name=name), name
    archived: tuple[str, ...] = list_archive_names(db_path=db_path, schema="prod")
    assert tuple(ARCHIVE_NAME_PATTERN.sub(r"\g<logical_name>", name) for name in archived) == (
        test_case.expected_archived_original_names
    )
    assert (
        probe_fingerprint_count(db_path=db_path, schema="prod")
        == test_case.expected_fingerprint_probe_count_after
    )
    assert snapshot_schema_contents(db_path=db_path, schemas=("dev",)) == dev_before
    assert probe_fingerprint_count(db_path=db_path, schema="dev") == SEEDED_PROBE_FINGERPRINT_COUNT


@pytest.mark.parametrize(
    "test_case",
    [
        JanitorJobRefusalE2ETestCase(
            description="a build job is not a janitor job",
            janitor_command=("--no-color", "janitor", "--job", "nightly_job", "--auto-approve"),
            expected_output_fragments=(
                "'nightly_job' is a build job, not a janitor job",
                "sqb build --select job:nightly_job",
            ),
        ),
        JanitorJobRefusalE2ETestCase(
            description="an undeclared job is refused",
            janitor_command=("--no-color", "janitor", "--job", "absent", "--auto-approve"),
            expected_output_fragments=("no job named 'absent'",),
        ),
        JanitorJobRefusalE2ETestCase(
            description="a target the job does not clean up is refused",
            janitor_command=(
                "--no-color",
                "janitor",
                "--job",
                "cleanup_job",
                "--target",
                "dev",
                "--auto-approve",
            ),
            expected_output_fragments=("janitor job 'cleanup_job' cleans up prod, not 'dev'",),
        ),
        JanitorJobRefusalE2ETestCase(
            description="a typed value out of range is refused as without a job",
            janitor_command=(
                "--no-color",
                "janitor",
                "--job",
                "cleanup_job",
                "--retention-days",
                "-1",
                "--auto-approve",
            ),
            expected_output_fragments=("janitor --retention-days must be >= 0",),
        ),
        JanitorJobRefusalE2ETestCase(
            description="a preview through another target's connection is refused",
            janitor_command=("--no-color", "janitor", "--job", "cleanup_job", "--as", "dev"),
            expected_output_fragments=("cannot be combined with --as",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_job_that_cannot_run_as_janitor_when_running_janitor_with_job_then_nothing_changes(
    test_case: JanitorJobRefusalE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_janitor_job_project(
        tmp_path=tmp_path, project_name="janitor_job_refusals"
    )
    db_path: Path = project_dir / "janitor.duckdb"
    before: tuple[object, ...] = snapshot_schema_contents(db_path=db_path, schemas=("dev", "prod"))

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.janitor_command, project_dir=project_dir
    )

    assert result.returncode == 1, result.stdout + result.stderr
    for fragment in test_case.expected_output_fragments:
        assert fragment in result.stdout + result.stderr
    assert snapshot_schema_contents(db_path=db_path, schemas=("dev", "prod")) == before


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
