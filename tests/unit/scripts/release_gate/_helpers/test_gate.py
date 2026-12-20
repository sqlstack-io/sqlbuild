import os
import subprocess
from pathlib import Path
from typing import Any

import pytest

from scripts.release_gate._helpers.gate import get_release_gate_errors, verify_check_name
from scripts.release_gate.models import WorkflowEvent
from tests.unit.scripts.release_gate._helpers._test_types import (
    GateViolationTestCase,
    RecheckTestCase,
    RepositoryGateTestCase,
    UnchangedReleaseTestCase,
    VerificationSuitesTestCase,
    VerifyCheckNameTestCase,
)
from tests.unit.scripts.release_gate._helpers.helpers import (
    REPOSITORY,
    REPOSITORY_ROOT,
    read_verify_job,
    run_recheck,
    run_unchanged_release,
    write_workflows,
)

RELEASE_AWARE_NAME: str = (
    "${{ (github.event_name == 'pull_request'"
    " && github.event.pull_request.head.repo.full_name == github.repository"
    " && startsWith(github.event.pull_request.head.ref, 'release-please--branches--'))"
    " && 'Release pull request suites'"
    " || ((github.event.action == 'labeled' || github.event.action == 'unlabeled')"
    " && github.event.label.name != 'full-verify')"
    " && (needs.carry_verify.outputs.verified == 'true' && 'Verify'"
    " || 'Label change (nothing verified)')"
    " || needs.changes.outputs.partial == 'true' && 'Fast core (label full-verify for Verify)'"
    " || 'Verify' }}"
)


@pytest.mark.parametrize(
    "test_case",
    [
        RepositoryGateTestCase(
            description="repository workflows gate release pull requests on the release checks",
            expected_errors=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_repository_workflows_when_checking_release_gate_then_returns_no_errors(
    test_case: RepositoryGateTestCase,
) -> None:
    assert get_release_gate_errors(REPOSITORY_ROOT) == test_case.expected_errors


@pytest.mark.parametrize(
    "test_case",
    [
        VerifyCheckNameTestCase(
            description="Release Please pull request reports under another name",
            event_name="pull_request",
            head_ref="release-please--branches--main",
            head_repository=REPOSITORY,
            expected_name="Release pull request suites",
        ),
        VerifyCheckNameTestCase(
            description="feature pull request reports Verify",
            event_name="pull_request",
            head_ref="feature/inventory-sync",
            head_repository=REPOSITORY,
            expected_name="Verify",
        ),
        VerifyCheckNameTestCase(
            description="fork pull request from a release-like branch reports Verify",
            event_name="pull_request",
            head_ref="release-please--branches--main",
            head_repository="contributor/example-project",
            expected_name="Verify",
        ),
        VerifyCheckNameTestCase(
            description="fast-core pull request reports under another name",
            event_name="pull_request",
            head_ref="feature/inventory-sync",
            head_repository=REPOSITORY,
            expected_name="Fast core (label full-verify for Verify)",
            action="synchronize",
            partial="true",
        ),
        VerifyCheckNameTestCase(
            description="unrelated label reports under another name",
            event_name="pull_request",
            head_ref="feature/inventory-sync",
            head_repository=REPOSITORY,
            expected_name="Label change (nothing verified)",
            action="labeled",
            label="documentation",
        ),
        VerifyCheckNameTestCase(
            description="unrelated label after an earlier pass on the commit reports Verify",
            event_name="pull_request",
            head_ref="feature/inventory-sync",
            head_repository=REPOSITORY,
            expected_name="Verify",
            action="unlabeled",
            label="release-freeze",
            carried="true",
        ),
        VerifyCheckNameTestCase(
            description="release pull request label keeps its other name when a pass is carried",
            event_name="pull_request",
            head_ref="release-please--branches--main",
            head_repository=REPOSITORY,
            expected_name="Release pull request suites",
            action="labeled",
            label="autorelease: pending",
            carried="true",
        ),
        VerifyCheckNameTestCase(
            description="full-verify label reports Verify",
            event_name="pull_request",
            head_ref="feature/inventory-sync",
            head_repository=REPOSITORY,
            expected_name="Verify",
            action="labeled",
            label="full-verify",
            partial="false",
        ),
        VerifyCheckNameTestCase(
            description="unclassified pull request reports Verify, which then fails",
            event_name="pull_request",
            head_ref="feature/inventory-sync",
            head_repository=REPOSITORY,
            expected_name="Verify",
            action="synchronize",
        ),
        VerifyCheckNameTestCase(
            description="merge group reports Verify",
            event_name="merge_group",
            head_ref=None,
            head_repository=None,
            expected_name="Verify",
        ),
        VerifyCheckNameTestCase(
            description="manual run reports Verify",
            event_name="workflow_dispatch",
            head_ref=None,
            head_repository=None,
            expected_name="Verify",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_event_when_naming_repository_verify_job_then_reports_expected_name(
    test_case: VerifyCheckNameTestCase,
) -> None:
    event: WorkflowEvent = WorkflowEvent(
        event_name=test_case.event_name,
        repository=REPOSITORY,
        head_ref=test_case.head_ref,
        head_repository=test_case.head_repository,
        action=test_case.action,
        label=test_case.label,
        partial=test_case.partial,
        carried=test_case.carried,
    )

    assert verify_check_name(job=read_verify_job(), event=event) == test_case.expected_name


@pytest.mark.parametrize(
    "test_case",
    [
        GateViolationTestCase(
            description="Verify job reports Verify for release pull requests",
            verify_job={"name": "Verify", "if": "always()"},
            expected_errors=(
                "A release pull request before the trusted release checks report can merge "
                "under .github/workflows/verify.yml.",
                "A release pull request pushed to after its trusted release checks passed can "
                "merge under .github/workflows/verify.yml.",
                "A feature pull request whose fast core passed without the full matrix it needs "
                "can merge under .github/workflows/verify.yml.",
                "A feature pull request whose only run followed an unrelated label can merge "
                "under .github/workflows/verify.yml.",
                "A release pull request labelled while an earlier run's Verify is carried can "
                "merge under .github/workflows/verify.yml.",
            ),
        ),
        GateViolationTestCase(
            description="Verify job renamed for every pull request",
            verify_job={
                "name": "${{ github.event_name == 'pull_request' && 'Suites' || 'Verify' }}",
                "if": "always()",
            },
            expected_errors=(
                "A feature pull request whose suites passed stays blocked under "
                ".github/workflows/verify.yml.",
                "A fork pull request from a release-like branch whose suites passed stays "
                "blocked under .github/workflows/verify.yml.",
                "A feature pull request labelled after its suites passed on the same commit "
                "stays blocked under .github/workflows/verify.yml.",
            ),
        ),
        GateViolationTestCase(
            description="Verify job can be skipped",
            verify_job={
                "name": RELEASE_AWARE_NAME,
                "if": "needs.changes.outputs.checks == 'true'",
            },
            expected_errors=(
                ".github/workflows/verify.yml job verify must run with `if: always()`: a skipped "
                "job satisfies a required check.",
            ),
        ),
        GateViolationTestCase(
            description="release checks never post Verify on the refreshed head",
            verify_job={"name": RELEASE_AWARE_NAME, "if": "always()"},
            release_checks_job={"steps": [{"uses": "actions/checkout@v4"}]},
            expected_errors=(
                ".github/workflows/release-please.yml job release-checks must need "
                "release-please, so it checks the head after the lockfile refresh.",
                ".github/workflows/release-please.yml job release-checks must check out the "
                "release branch, so it posts Verify on the branch's current head.",
                ".github/workflows/release-please.yml job release-checks never posts a "
                "successful Verify status, so release pull requests could never merge.",
            ),
        ),
        GateViolationTestCase(
            description="release-aware Verify job with valid release checks",
            verify_job={"name": RELEASE_AWARE_NAME, "if": "always()"},
            expected_errors=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_workflows_when_checking_release_gate_then_reports_violations(
    tmp_path: Path, test_case: GateViolationTestCase
) -> None:
    write_workflows(
        root=tmp_path,
        verify_job=test_case.verify_job,
        release_checks_job=test_case.release_checks_job,
    )

    assert get_release_gate_errors(tmp_path) == test_case.expected_errors


@pytest.mark.parametrize(
    "test_case",
    [
        VerificationSuitesTestCase("both selected suites pass", "true", "success", "success", 0),
        VerificationSuitesTestCase(
            "native failure cannot be masked by static success", "true", "success", "failure", 1
        ),
        VerificationSuitesTestCase(
            "selected native skip fails closed", "true", "success", "skipped", 1
        ),
        VerificationSuitesTestCase(
            "native cancellation fails closed", "true", "success", "cancelled", 1
        ),
        VerificationSuitesTestCase(
            "static failure cannot be masked by native success", "true", "failure", "success", 1
        ),
        VerificationSuitesTestCase(
            "docs-only skips terminate successfully", "false", "skipped", "skipped", 0
        ),
        VerificationSuitesTestCase(
            "minimum Rust failure cannot be masked by native success",
            "true",
            "success",
            "success",
            1,
            (("MINIMUM_RUST_RESULT", "failure"),),
        ),
        VerificationSuitesTestCase(
            "selected minimum Rust skip fails closed",
            "true",
            "success",
            "success",
            1,
            (("MINIMUM_RUST_RESULT", "skipped"),),
        ),
        VerificationSuitesTestCase(
            "docs-only skips the minimum Rust check",
            "false",
            "skipped",
            "skipped",
            0,
            (("MINIMUM_RUST_RESULT", "skipped"),),
        ),
        VerificationSuitesTestCase(
            "full run whose selected suites passed",
            "true",
            "success",
            "success",
            0,
            (
                ("PARTIAL", "false"),
                ("LABEL_ONLY", "false"),
                ("DUCKDB_SELECTED", "true"),
                ("RECOVERY_SELECTED", "true"),
            ),
        ),
        VerificationSuitesTestCase(
            "full run with a selected suite skipped fails closed",
            "true",
            "success",
            "success",
            1,
            (
                ("PARTIAL", "false"),
                ("LABEL_ONLY", "false"),
                ("RECOVERY_SELECTED", "true"),
                ("SCHEDULER_RECOVERY_RESULT", "skipped"),
            ),
        ),
        VerificationSuitesTestCase(
            "full run with selected wheels skipped fails closed",
            "true",
            "success",
            "success",
            1,
            (
                ("PARTIAL", "false"),
                ("LABEL_ONLY", "false"),
                ("WHEELS_SELECTED", "true"),
                ("WHEELS_RESULT", "skipped"),
                ("COMPOSE_RESULT", "skipped"),
            ),
        ),
        VerificationSuitesTestCase(
            "fast core passes while the full matrix waits for its label",
            "true",
            "success",
            "success",
            0,
            (
                ("PARTIAL", "true"),
                ("LABEL_ONLY", "false"),
                ("DUCKDB_SELECTED", "true"),
                ("E2E_SHARDS_RESULT", "skipped"),
            ),
        ),
        VerificationSuitesTestCase(
            "fast core cannot mask a static failure",
            "true",
            "failure",
            "success",
            1,
            (("PARTIAL", "true"), ("LABEL_ONLY", "false")),
        ),
        VerificationSuitesTestCase(
            "unrelated label run verifies nothing",
            "true",
            "skipped",
            "skipped",
            0,
            (
                ("LABEL_ONLY", "true"),
                ("CHANGES_RESULT", "skipped"),
                ("LOCKFILE_RESULT", "skipped"),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_selected_suites_when_aggregating_then_failures_and_skips_resolve(
    test_case: VerificationSuitesTestCase,
) -> None:
    job: dict[str, Any] = read_verify_job()
    assert "native_checks" in job["needs"]
    assert "minimum_rust" in job["needs"]
    step: dict[str, Any] = job["steps"][0]
    environment: dict[str, str] = {name: "success" for name in step["env"]}
    environment.update(
        CHECKS_SELECTED=test_case.selected,
        CHECKS_RESULT=test_case.checks,
        NATIVE_CHECKS_RESULT=test_case.native_checks,
    )
    environment.update(dict(test_case.environment))
    result: subprocess.CompletedProcess[str] = subprocess.run(
        ["bash", "-e", "-c", step["run"]],
        env=os.environ | environment,
        capture_output=True,
        text=True,
        check=False,
        timeout=5,
    )
    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr


@pytest.mark.parametrize(
    "test_case",
    [
        RecheckTestCase(
            "last issue closed while search still lists it",
            (),
            True,
            "Held by nightly Verify: open nightly-verify issues",
            True,
            "Started Release Please on main to re-check the held release",
        ),
        RecheckTestCase(
            "another issue still open",
            (1799,),
            True,
            "Held by nightly Verify: open nightly-verify issues",
            False,
            "Another nightly-verify issue is still open; releases stay held",
        ),
        RecheckTestCase(
            "release not held",
            (),
            True,
            "passed",
            False,
            "The release pull request is not held by nightly Verify",
        ),
        RecheckTestCase(
            "no release pull request",
            (),
            False,
            "Held by nightly Verify: open nightly-verify issues",
            False,
            "No release pull request is open",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_closed_nightly_issue_when_rechecking_then_only_a_held_release_restarts(
    test_case: RecheckTestCase, tmp_path: Path
) -> None:
    result, calls = run_recheck(
        tmp_path,
        open_issues=test_case.open_issues,
        release_open=test_case.release_open,
        verify=test_case.verify,
    )
    assert result.returncode == 0, result.stdout + result.stderr
    assert ("workflow run release-please.yml --ref main" in calls) is test_case.expected_dispatch
    assert result.stdout.strip() == test_case.expected_message
    summary: str = (tmp_path / "summary.md").read_text(encoding="utf-8")
    assert summary.strip() == test_case.expected_message


@pytest.mark.parametrize(
    "test_case",
    [
        UnchangedReleaseTestCase(
            description="a head that never got Verify is checked on any run",
            verify=None,
            verify_description="",
            event_name="push",
            run_attempt="1",
            expected_branch="release-branch",
        ),
        UnchangedReleaseTestCase(
            description="a head the nightly Verify holds is checked again on any run",
            verify="failure",
            verify_description="Held by nightly Verify: open nightly-verify issues",
            event_name="push",
            run_attempt="1",
            expected_branch="release-branch",
        ),
        UnchangedReleaseTestCase(
            description="a pending head is not checked again by a push to main",
            verify="pending",
            verify_description="started",
            event_name="push",
            run_attempt="1",
            expected_branch="",
        ),
        UnchangedReleaseTestCase(
            description="a pending head left by a run that died is checked again by a run started by hand",
            verify="pending",
            verify_description="started",
            event_name="workflow_dispatch",
            run_attempt="1",
            expected_branch="release-branch",
        ),
        UnchangedReleaseTestCase(
            description="a head that passed is not checked again",
            verify="success",
            verify_description="passed",
            event_name="workflow_dispatch",
            run_attempt="2",
            expected_branch="",
        ),
        UnchangedReleaseTestCase(
            description="a failed head is not checked again by a push to main",
            verify="failure",
            verify_description="failed",
            event_name="push",
            run_attempt="1",
            expected_branch="",
        ),
        UnchangedReleaseTestCase(
            description="a failed head is checked again by a run started by hand",
            verify="failure",
            verify_description="failed",
            event_name="workflow_dispatch",
            run_attempt="1",
            expected_branch="release-branch",
        ),
        UnchangedReleaseTestCase(
            description="a failed head is checked again by a re-run",
            verify="error",
            verify_description="failed",
            event_name="push",
            run_attempt="2",
            expected_branch="release-branch",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_unchanged_release_when_release_please_runs_then_only_an_unchecked_head_is_checked(
    test_case: UnchangedReleaseTestCase, tmp_path: Path
) -> None:
    branch: str = run_unchanged_release(
        tmp_path,
        verify=test_case.verify,
        description=test_case.verify_description,
        event_name=test_case.event_name,
        run_attempt=test_case.run_attempt,
    )
    assert branch == test_case.expected_branch, test_case.description


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
