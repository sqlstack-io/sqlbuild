"""Exercise the one-skip-decision boundary through Fensu's real Rust analyzer."""

import subprocess
from pathlib import Path

import pytest

from tests.integration.scripts.fensu_policy._test_types import SkipDecisionTestCase
from tests.integration.scripts.fensu_policy.helpers import check_rust, write_rust_rule_project

_PUBLISHER: tuple[str, ...] = ("crates/sqlbuild-python/src/snapshot.rs=Publishes node deps.",)
_SNAPSHOT: str = 'pub fn publish(node: &mut Node) { node.definition["deps"] = deps(); }\n'


@pytest.mark.parametrize(
    "test_case",
    [
        SkipDecisionTestCase(
            description="selection seeding core with how upstream nodes ended",
            files={
                "snapshot.rs": _SNAPSHOT,
                "selection.rs": (
                    '// Never walk definition.get("deps") here; core decides.\n'
                    "pub fn seeds(ended: &[Ended]) -> Vec<Seed> { upstream_seeds(ended) }\n"
                    'pub fn argv() -> Vec<&str> { start(&["deps"]) }\n'
                ),
            },
            allowed=_PUBLISHER,
            expected_returncode=0,
            expected_faults=(),
        ),
        SkipDecisionTestCase(
            description="selection walking a published node's deps to skip readers",
            files={
                "snapshot.rs": _SNAPSHOT,
                "selection.rs": (
                    "pub fn skipped(node: &Node) -> bool {\n"
                    '    node.definition.get("deps").is_some()\n'
                    "}\n"
                ),
            },
            allowed=_PUBLISHER,
            expected_returncode=1,
            expected_faults=(" --> crates/sqlbuild-python/src/selection.rs:2:0",),
        ),
        SkipDecisionTestCase(
            description="worker indexing deps and walking the shared upstream accessor",
            files={
                "snapshot.rs": _SNAPSHOT,
                "worker.rs": (
                    "pub fn walk(input: &Input, node: &Node) {\n"
                    '    let first = &node.definition["deps"];\n'
                    '    let more = upstream_keys(input, "orders");\n'
                    "}\n"
                ),
            },
            allowed=_PUBLISHER,
            expected_returncode=1,
            expected_faults=(
                " --> crates/sqlbuild-python/src/worker.rs:2:0",
                " --> crates/sqlbuild-python/src/worker.rs:3:0",
            ),
        ),
        SkipDecisionTestCase(
            description="allowed path that no longer reads deps",
            files={"snapshot.rs": "pub fn publish() {}\n"},
            allowed=_PUBLISHER,
            expected_returncode=1,
            expected_faults=(
                "allowed path crates/sqlbuild-python/src/snapshot.rs no longer names",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_rust_reading_published_deps_when_checking_then_only_unallowed_code_faults(
    tmp_path: Path, test_case: SkipDecisionTestCase
) -> None:
    write_rust_rule_project(
        root=tmp_path,
        rule=("skip_decision", "XSB082", "allowed_paths"),
        entries=test_case.allowed,
        files=test_case.files,
    )

    result: subprocess.CompletedProcess[str] = check_rust(root=tmp_path)

    assert result.returncode == test_case.expected_returncode, result.stdout + result.stderr
    assert result.stdout.count("XSB082") == len(test_case.expected_faults), result.stdout
    assert all(fault in result.stdout for fault in test_case.expected_faults), result.stdout
    assert "src/snapshot.rs:" not in result.stdout
