"""Exercise the liveness boundary through the Rust analyzer."""

import subprocess
from pathlib import Path

import pytest

from tests.integration.scripts.fensu_policy._test_types import LivenessTestCase
from tests.integration.scripts.fensu_policy.helpers import check_rust, write_rust_rule_project


@pytest.mark.parametrize(
    "test_case",
    [
        LivenessTestCase(
            description="only the fixed handle",
            source="use crate::liveness::models::Liveness;",
            expected_faults=0,
        ),
        LivenessTestCase(
            description="aliased writer",
            source="use crate::store::main::begin::begin as open;",
            expected_faults=1,
        ),
        LivenessTestCase(
            description="unrestricted store",
            source="use crate::store::models::ControlStore;",
            expected_faults=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_writer_import_when_checking_liveness_then_only_the_guarded_import_fails(
    tmp_path: Path,
    test_case: LivenessTestCase,
) -> None:
    write_rust_rule_project(
        root=tmp_path,
        rule=("liveness", "XSB084", "liveness_paths"),
        entries=("crates/sqlbuild-python/src/probe.rs=No writer access.",),
        files={
            "probe.rs": "// No ControlStore\n" + test_case.source,
            "command.rs": "use crate::store::main::begin::begin;",
        },
    )
    result: subprocess.CompletedProcess[str] = check_rust(root=tmp_path)
    assert result.returncode == int(test_case.expected_faults > 0), result.stderr
    assert result.stdout.count("XSB084") == test_case.expected_faults, result.stdout
    assert result.stdout.count("probe.rs:2:0") == test_case.expected_faults, result.stdout
