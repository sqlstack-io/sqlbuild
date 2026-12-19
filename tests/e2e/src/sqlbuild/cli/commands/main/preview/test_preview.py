"""`sqb preview` runs one model's query read-only, its row limit placed in the query."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.preview._test_types import (
    PreviewLimitTestCase,
    PreviewReadTestCase,
    PreviewTextErrorTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.preview.helpers import (
    PreviewOutcome,
    built_project,
    guarded_project,
    preview_outcome,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb


@pytest.mark.parametrize(
    "test_case",
    (
        PreviewReadTestCase(
            description="a target without defer_preview_to names its unbuilt upstreams",
            command=("preview", "order_names", "--target", "qa", "--json"),
            expected_returncode=1,
            expected_outcome=PreviewOutcome(
                unbuilt=("customers", "orders"), read_from=None, order_ids=(), relations=()
            ),
        ),
        PreviewReadTestCase(
            description="defer_preview_to reads the unbuilt upstream there and the built one locally",
            command=("preview", "order_names", "--json"),
            expected_returncode=0,
            expected_outcome=PreviewOutcome(
                unbuilt=(),
                read_from={"target": "prod", "models": ["orders"]},
                order_ids=(0, 1),
                relations=("dev.customers", "prod.orders"),
            ),
        ),
        PreviewReadTestCase(
            description="--defer-to overrides defer_preview_to",
            command=("preview", "order_names", "--defer-to", "staging", "--json"),
            expected_returncode=0,
            expected_outcome=PreviewOutcome(
                unbuilt=(),
                read_from={"target": "staging", "models": ["orders"]},
                order_ids=(0, 1, 2, 3),
                relations=("dev.customers", "staging.orders"),
            ),
        ),
        PreviewReadTestCase(
            description="--defer-to gives a target without the setting somewhere to read",
            command=("preview", "order_names", "--target", "qa", "--defer-to", "staging", "--json"),
            expected_returncode=0,
            expected_outcome=PreviewOutcome(
                unbuilt=(),
                read_from={"target": "staging", "models": ["customers", "orders"]},
                order_ids=(0, 1, 2, 3),
                relations=("staging.customers", "staging.orders"),
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_targets_built_differently_when_previewing_then_upstreams_are_read_where_they_are_built(
    tmp_path: Path,
    test_case: PreviewReadTestCase,
) -> None:
    project_dir: Path = built_project(tmp_path)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command, project_dir=project_dir
    )

    assert (result.returncode, preview_outcome(result.stdout)) == (
        test_case.expected_returncode,
        test_case.expected_outcome,
    ), result.stderr


@pytest.mark.parametrize(
    "test_case",
    (
        PreviewTextErrorTestCase(
            description="an unbuilt upstream is named with both fixes",
            command=("preview", "order_names", "--target", "qa"),
            expected_stderr_fragments=("C330", "customers, orders", "--defer-to"),
        ),
        PreviewTextErrorTestCase(
            description="a limit below 1 is refused",
            command=("preview", "order_names", "--limit", "0"),
            expected_stderr_fragments=("C332", "at least 1"),
        ),
        PreviewTextErrorTestCase(
            description="a missing model is a usage error naming the argument",
            command=("preview",),
            expected_stderr_fragments=("C900", "the following arguments are required: model"),
            expected_returncode=2,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_preview_that_cant_show_rows_when_run_as_text_then_the_error_says_why(
    tmp_path: Path,
    test_case: PreviewTextErrorTestCase,
) -> None:
    project_dir: Path = built_project(tmp_path)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command, project_dir=project_dir
    )

    assert result.returncode == test_case.expected_returncode, result.stderr
    assert all(fragment in result.stderr for fragment in test_case.expected_stderr_fragments), (
        result.stderr
    )


@pytest.mark.parametrize(
    "test_case",
    (
        PreviewLimitTestCase(
            description="the largest limit the server allows", limit=1000, expected_rows=1000
        ),
        PreviewLimitTestCase(description="the default dialog limit", limit=100, expected_rows=100),
    ),
    ids=lambda case: case.description,
)
def test_given_rows_past_the_limit_raise_when_previewing_then_the_warehouse_never_reads_them(
    tmp_path: Path,
    test_case: PreviewLimitTestCase,
) -> None:
    project_dir: Path = guarded_project(tmp_path)

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("preview", "guarded_orders", "--limit", str(test_case.limit), "--json"),
        project_dir=project_dir,
    )

    assert result.returncode == 0, result.stdout + result.stderr
    assert len(json.loads(result.stdout)["rows"]) == test_case.expected_rows
