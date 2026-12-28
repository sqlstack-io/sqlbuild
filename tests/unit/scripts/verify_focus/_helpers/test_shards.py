import json
from pathlib import Path

import pytest

from scripts.verify_focus._helpers.shards import focused_shards, shard_paths
from scripts.verify_focus.exceptions import VerifyFocusError
from scripts.verify_focus.main.select import run_verify_focus
from tests.unit.scripts.verify_focus._helpers._test_types import (
    FocusTestCase,
    MissingShardTestCase,
    SelectTestCase,
    ShardPathsTestCase,
)
from tests.unit.scripts.verify_focus._helpers.helpers import ALL_TARGETS, MAKEFILE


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
            description="contract and type checks, which the offline BigQuery E2Es guard",
            changed=(
                "crates/sqlbuild-analysis/src/analysis_route/_helpers/dialects/tsql_dialect.rs",
            ),
            expected_shards=("CLI commands",),
        ),
        FocusTestCase(
            description="docs only",
            changed=("docs/guide.md",),
            expected_shards=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_changed_paths_when_focusing_then_only_touched_shards_run(
    test_case: FocusTestCase,
) -> None:
    shards: tuple[str, ...] = focused_shards(changed=test_case.changed, paths=shard_paths(MAKEFILE))

    assert shards == test_case.expected_shards


@pytest.mark.parametrize(
    "test_case",
    [
        ShardPathsTestCase(
            description="continued lines join into one shard's paths",
            makefile=MAKEFILE,
            expected_paths={
                "build core": (
                    "tests/e2e/build/no_tests_no_audits",
                    "tests/e2e/build/test_audit_gates.py",
                ),
                "build incremental": ("tests/e2e/build/incremental",),
                "CLI data": ("tests/e2e/cli/data",),
                "CLI commands": ("tests/e2e/cli/commands",),
                "CLI inspection": ("tests/e2e/cli/inspection",),
                "integrations": ("tests/e2e/integrations",),
            },
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_makefile_when_reading_shards_then_variables_are_dropped(
    test_case: ShardPathsTestCase,
) -> None:
    paths: dict[str, tuple[str, ...]] = shard_paths(test_case.makefile)

    assert paths == test_case.expected_paths


@pytest.mark.parametrize(
    "test_case",
    [
        MissingShardTestCase(
            description="a shard variable the Makefile does not define",
            makefile=MAKEFILE.replace("E2E_DUCKDB_INTEGRATIONS_PATHS", "OTHER_PATHS"),
            expected_message="E2E_DUCKDB_INTEGRATIONS_PATHS",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_makefile_without_a_shard_when_reading_shards_then_it_refuses(
    test_case: MissingShardTestCase,
) -> None:
    with pytest.raises(VerifyFocusError, match=test_case.expected_message):
        shard_paths(test_case.makefile)


@pytest.mark.parametrize(
    "test_case",
    [
        SelectTestCase(
            description="a pull request runs only the shards it touches",
            changed_paths="tests/e2e/cli/commands/test_run.py\0docs/guide.md\0",
            extra_arguments=(),
            expected_targets=["test-e2e-duckdb-cli"],
        ),
        SelectTestCase(
            description="a full run runs every shard",
            changed_paths="tests/e2e/cli/commands/test_run.py\0",
            extra_arguments=("--full",),
            expected_targets=ALL_TARGETS,
        ),
        SelectTestCase(
            description="a docs-only pull request runs no shard",
            changed_paths="docs/guide.md\0",
            extra_arguments=(),
            expected_targets=[],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_change_when_selecting_then_it_prints_the_matrix(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], test_case: SelectTestCase
) -> None:
    (tmp_path / "Makefile").write_text(MAKEFILE)
    changed: Path = tmp_path / "changed"
    changed.write_text(test_case.changed_paths)

    run_verify_focus(
        ["--root", str(tmp_path), "--changed-paths", str(changed), *test_case.extra_arguments]
    )
    matrix: list[dict[str, str]] = json.loads(capsys.readouterr().out)

    assert [shard["target"] for shard in matrix] == test_case.expected_targets
