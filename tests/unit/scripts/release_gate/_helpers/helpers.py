import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Any

import yaml

REPOSITORY_ROOT: Path = Path(__file__).resolve().parents[5]
REPOSITORY: str = "example-org/example-project"
CONTEXTS: dict[str, Any] = {
    "github": {
        "event_name": "pull_request",
        "repository": REPOSITORY,
        "event": {"pull_request": {"head": {"ref": "Release-Please--branches--main"}}},
    }
}


def read_verify_job() -> dict[str, Any]:
    """Return the repository Verify workflow's aggregate job."""
    workflow: Any = yaml.safe_load(
        (REPOSITORY_ROOT / ".github/workflows/verify.yml").read_text(encoding="utf-8")
    )
    return workflow["jobs"]["verify"]


def write_workflows(
    *, root: Path, verify_job: dict[str, Any], release_checks_job: dict[str, Any]
) -> None:
    """Write a Verify workflow and a Release Please workflow holding the given jobs."""
    workflows: Path = root / ".github" / "workflows"
    workflows.mkdir(parents=True)
    (workflows / "verify.yml").write_text(
        yaml.safe_dump({"name": "Verify", "jobs": {"verify": verify_job}}), encoding="utf-8"
    )
    (workflows / "release-please.yml").write_text(
        yaml.safe_dump(
            {
                "name": "Release Please",
                "jobs": {
                    "release-please": {"runs-on": "ubuntu-24.04"},
                    "release-checks": release_checks_job,
                },
            }
        ),
        encoding="utf-8",
    )


# Stands in for gh in the release gate re-check: answers the issue and pull request lists from
# the JSON state file FAKE_GH_STATE, logs every call to FAKE_GH_LOG, and applies --jq with jq.
# Its search (gh issue list, gh pr list) still shows the issue that just closed as open, as
# GitHub's search index does for seconds after the event.
_FAKE_GH: str = r"""
import json, os, subprocess, sys

arguments = sys.argv[1:]
command = " ".join(arguments)
with open(os.environ["FAKE_GH_LOG"], "a", encoding="utf-8") as log:
    log.write(command + "\n")
with open(os.environ["FAKE_GH_STATE"], encoding="utf-8") as handle:
    state = json.load(handle)
reply = None
if arguments[:2] == ["issue", "list"]:
    reply = [{"number": number} for number in state["open_issues"] + [state["closed_issue"]]]
elif arguments[:2] == ["pr", "list"]:
    reply = [{"headRefOid": "release-head"}] if state["release_open"] else []
elif arguments[0] == "api" and "/issues?" in command:
    # May still list the issue that just closed; a pull request with the label is not an issue.
    reply = [{"number": number} for number in state["open_issues"] + [state["closed_issue"]]]
    reply.append({"number": 1801, "pull_request": {}})
elif arguments[0] == "api" and "/pulls?" in command:
    labels = [{"name": "autorelease: pending"}] if state["release_open"] else []
    reply = [{"head": {"sha": "feature-head"}, "labels": []}]
    reply.append({"head": {"sha": "release-head"}, "labels": labels})
elif arguments[0] == "api" and "/commits/release-head/status" in command:
    reply = {"statuses": [{"context": "Verify", "description": state["verify"]}]}
elif arguments[0] == "api":
    sys.exit(1)
if reply is not None and "--jq" in arguments:
    filter_ = arguments[arguments.index("--jq") + 1]
    sys.stdout.write(
        subprocess.run(
            ["jq", "-r", filter_], input=json.dumps(reply), capture_output=True, text=True,
            check=True,
        ).stdout
    )
elif reply is not None:
    sys.stdout.write(json.dumps(reply))
"""


def run_recheck(
    tmp_path: Path, *, open_issues: tuple[int, ...], release_open: bool, verify: str
) -> tuple[subprocess.CompletedProcess[str], str]:
    """Run the re-check step after nightly-verify issue #1800 closed, with `open_issues` still
    open, a release pull request open or not, and its Verify status description `verify`; return
    the result and the gh calls it made."""
    workflow: Any = yaml.safe_load(
        (REPOSITORY_ROOT / ".github/workflows/release-gate-recheck.yml").read_text(encoding="utf-8")
    )
    step: dict[str, Any] = workflow["jobs"]["recheck"]["steps"][0]
    bin_: Path = tmp_path / "bin"
    bin_.mkdir()
    gh: Path = bin_ / "gh"
    _ = gh.write_text(f"#!{sys.executable}\n{_FAKE_GH}", encoding="utf-8")
    gh.chmod(0o755)
    state: Path = tmp_path / "state.json"
    _ = state.write_text(
        json.dumps(
            {
                "open_issues": list(open_issues),
                "closed_issue": 1800,
                "release_open": release_open,
                "verify": verify,
            }
        ),
        encoding="utf-8",
    )
    log: Path = tmp_path / "gh.log"
    _ = log.write_text("", encoding="utf-8")
    result: subprocess.CompletedProcess[str] = subprocess.run(
        ["bash", "-e", "-c", step["run"]],
        env=os.environ
        | {
            "PATH": f"{bin_}{os.pathsep}{os.environ['PATH']}",
            "GH_TOKEN": "token",
            "GH_REPO": REPOSITORY,
            "CLOSED_ISSUE": "1800",
            "GITHUB_STEP_SUMMARY": str(tmp_path / "summary.md"),
            "FAKE_GH_STATE": str(state),
            "FAKE_GH_LOG": str(log),
        },
        capture_output=True,
        text=True,
        check=False,
        timeout=30,
    )
    return result, log.read_text(encoding="utf-8")


# Stands in for gh in Release Please's "Find the unchanged release pull request" step: release
# pull request #1802 on branch release-branch at release-head, whose Verify status is `verify`
# (none when null) with the description `description`, and no open nightly-verify issues; applies
# --jq with jq.
_UNCHANGED_FAKE_GH: str = r"""
import json, os, subprocess, sys

arguments = sys.argv[1:]
with open(os.environ["FAKE_GH_STATE"], encoding="utf-8") as handle:
    state = json.load(handle)
if arguments[:2] == ["pr", "list"]:
    reply = [{"number": 1802}]
elif arguments[:2] == ["pr", "view"]:
    reply = {"headRefName": "release-branch", "headRefOid": "release-head"}
elif arguments[:2] == ["issue", "list"]:
    reply = []
elif arguments[0] == "api" and "/commits/release-head/status" in arguments[1]:
    statuses = [
        {"context": "Verify", "state": state["verify"], "description": state["description"]}
    ]
    reply = {"statuses": statuses if state["verify"] else []}
else:
    sys.exit(1)
filter_ = arguments[arguments.index("--jq") + 1]
sys.stdout.write(
    subprocess.run(
        ["jq", "-r", filter_], input=json.dumps(reply), capture_output=True, text=True, check=True
    ).stdout
)
"""


def run_unchanged_release(
    tmp_path: Path, *, verify: str | None, description: str, event_name: str, run_attempt: str
) -> str:
    """Run Release Please's "Find the unchanged release pull request" step with the release head's
    Verify state `verify` and description `description`, for a run of `event_name` on attempt
    `run_attempt`; return the release branch it hands to the release checks, or "" for none."""
    workflow: Any = yaml.safe_load(
        (REPOSITORY_ROOT / ".github/workflows/release-please.yml").read_text(encoding="utf-8")
    )
    steps: dict[str, dict[str, Any]] = {
        step.get("id", ""): step for step in workflow["jobs"]["release-please"]["steps"]
    }
    step: dict[str, Any] = steps["open_release"]
    bin_: Path = tmp_path / "bin"
    bin_.mkdir()
    gh: Path = bin_ / "gh"
    _ = gh.write_text(f"#!{sys.executable}\n{_UNCHANGED_FAKE_GH}", encoding="utf-8")
    gh.chmod(0o755)
    state: Path = tmp_path / "state.json"
    _ = state.write_text(
        json.dumps({"verify": verify, "description": description}), encoding="utf-8"
    )
    output: Path = tmp_path / "output"
    _ = output.write_text("", encoding="utf-8")
    result: subprocess.CompletedProcess[str] = subprocess.run(
        ["bash", "-e", "-c", step["run"]],
        env=os.environ
        | {
            "PATH": f"{bin_}{os.pathsep}{os.environ['PATH']}",
            "GITHUB_REPOSITORY": REPOSITORY,
            "GITHUB_EVENT_NAME": event_name,
            "GITHUB_RUN_ATTEMPT": run_attempt,
            "GITHUB_OUTPUT": str(output),
            "FAKE_GH_STATE": str(state),
        },
        capture_output=True,
        text=True,
        check=False,
        timeout=30,
    )
    assert result.returncode == 0, result.stdout + result.stderr
    outputs: dict[str, str] = dict(
        line.split("=", 1) for line in output.read_text(encoding="utf-8").splitlines()
    )
    assert outputs.get("pr") == "1802", outputs
    return outputs.get("branch", "")
