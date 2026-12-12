import json
from pathlib import Path

import pytest

from scripts.verify_focus._helpers.shards import focused_shards, shard_paths
from scripts.verify_focus.main.select import run_verify_focus
from tests.unit.scripts.verify_focus._helpers._test_types import FocusTestCase

_MAKEFILE: str = """\
E2E_DUCKDB_BUILD_CORE_PATHS := \\
\ttests/e2e/build/no_tests_no_audits \\
\ttests/e2e/build/test_audit_gates.py
E2E_DUCKDB_BUILD_INCREMENTAL_PATHS := tests/e2e/build/incremental $(E2E_EXTRA)
E2E_DUCKDB_CLI_DATA_PATHS := tests/e2e/cli/data
E2E_DUCKDB_CLI_PATHS := tests/e2e/cli/commands
E2E_DUCKDB_INSPECTION_PATHS := tests/e2e/cli/inspection
E2E_DUCKDB_INTEGRATIONS_PATHS := tests/e2e/integrations
"""


@pytest.mark.parametrize(
    "test_case",
    [
        FocusTestCase(
            description="a file inside a shard's test directory",
            changed=("tests/e2e/build/no_tests_no_audits/test_plain.py",),
            expected_shards=("build core",),
        ),
        FocusTestCase(
            description="a shard's own test file, named exactly",
            changed=("tests/e2e/build/test_audit_gates.py",),
            expected_shards=("build core",),
        ),
        FocusTestCase(
            description="a sibling whose name only starts like a shard's directory",
            changed=("tests/e2e/cli/data_helpers.py", "src/sqlbuild/executor/builder.py"),
            expected_shards=(),
        ),
        FocusTestCase(
            description="product code a shard guards",
            changed=("src/sqlbuild/executor/python_nodes/run.py",),
            expected_shards=("build core",),
        ),
        FocusTestCase(
            description="several shards, reported in shard order whatever the change's order",
            changed=(
                "src/sqlbuild/integrations/dbt/read.py",
                "tests/e2e/cli/inspection/test_show.py",
                "tests/e2e/build/incremental/test_merge.py",
            ),
            expected_shards=("build incremental", "CLI inspection", "integrations"),
        ),
        FocusTestCase(
            description="docs only",
            changed=("docs/guide.md",),
            expected_shards=(),
        ),
    ],
    ids=lambda test_case: test_case.description,
)
def test_given_changed_paths_when_focusing_then_only_touched_shards_run(
    test_case: FocusTestCase,
) -> None:
    assert (
        focused_shards(changed=test_case.changed, paths=shard_paths(_MAKEFILE))
        == test_case.expected_shards
    )


def test_given_a_makefile_when_reading_shards_then_continuations_join_and_variables_drop() -> None:
    paths: dict[str, tuple[str, ...]] = shard_paths(_MAKEFILE)
    assert paths["build core"] == (
        "tests/e2e/build/no_tests_no_audits",
        "tests/e2e/build/test_audit_gates.py",
    )
    assert paths["build incremental"] == ("tests/e2e/build/incremental",)


def test_given_a_makefile_without_a_shard_when_reading_shards_then_it_refuses() -> None:
    with pytest.raises(ValueError, match="E2E_DUCKDB_INTEGRATIONS_PATHS"):
        shard_paths(_MAKEFILE.replace("E2E_DUCKDB_INTEGRATIONS_PATHS", "OTHER_PATHS"))


@pytest.mark.parametrize(
    ("full", "expected_targets"),
    [
        (False, ["test-e2e-duckdb-cli"]),
        (
            True,
            [
                "test-e2e-duckdb-build-core",
                "test-e2e-duckdb-build-incremental",
                "test-e2e-duckdb-cli-data",
                "test-e2e-duckdb-cli",
                "test-e2e-duckdb-inspection",
                "test-e2e-duckdb-integrations",
            ],
        ),
    ],
    ids=["focused", "full"],
)
def test_given_a_change_when_selecting_then_it_prints_the_matrix(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    full: bool,
    expected_targets: list[str],
) -> None:
    (tmp_path / "Makefile").write_text(_MAKEFILE)
    changed: Path = tmp_path / "changed"
    changed.write_text("tests/e2e/cli/commands/test_run.py\0docs/guide.md\0")
    arguments: list[str] = ["--root", str(tmp_path), "--changed-paths", str(changed)]
    assert run_verify_focus([*arguments, "--full"] if full else arguments) == 0
    assert [shard["target"] for shard in json.loads(capsys.readouterr().out)] == expected_targets
