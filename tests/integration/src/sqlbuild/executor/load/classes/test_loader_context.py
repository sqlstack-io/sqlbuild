"""Integration tests that a type checker reads every member of a loader's `ctx` with no casts."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

import pytest

from tests.integration.src.sqlbuild.executor.load.classes._test_types import (
    LoaderContextTypingTestCase,
)

_LOADER_MODULE: str = (
    "from datetime import datetime\n\n"
    "import sqlload_api as sl\n\n"
    "from sqlbuild.loaders import LoaderContext, loader\n\n\n"
    '@loader(write_strategy="append", cursor_column="updated_at", connection="orders_api")\n'
    "def raw_orders(ctx: LoaderContext) -> object:\n"
    "{body}\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        LoaderContextTypingTestCase(
            description="the cursor window, the log and http type-check without casts",
            body=(
                "    start: datetime | None = ctx.cursor_value\n"
                "    end: datetime | None = ctx.cursor_end\n"
                '    ctx.log.info(f"loading {ctx.destination_name} from {start} to {end}")\n'
                "    api: sl.Http = ctx.http()\n"
                '    return api.paginate("/orders", paginator=sl.next_link("$.next"), select="$.items")'
            ),
            expected_exit_code=0,
            expected_fragments=("All checks passed!",),
        ),
        LoaderContextTypingTestCase(
            description="a member SQLBuild does not have is reported",
            body="    return ctx.cursor_window",
            expected_exit_code=1,
            expected_fragments=("cursor_window",),
        ),
        LoaderContextTypingTestCase(
            description="a SQLBuild member is read with its own type",
            body="    return ctx.destination_name + 1",
            expected_exit_code=1,
            expected_fragments=("unsupported-operator",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_loader_annotated_with_loader_context_when_type_checking_then_members_are_typed(
    test_case: LoaderContextTypingTestCase, tmp_path: Path
) -> None:
    module: Path = tmp_path / "loader.py"
    module.write_text(_LOADER_MODULE.format(body=test_case.body))

    checked: subprocess.CompletedProcess[str] = subprocess.run(
        [str(Path(sys.executable).parent / "ty"), "check", "--python", sys.executable, str(module)],
        capture_output=True,
        text=True,
        check=False,
    )
    report: str = checked.stdout + checked.stderr

    assert checked.returncode == test_case.expected_exit_code, report
    assert [fragment in report for fragment in test_case.expected_fragments] == [
        True for _ in test_case.expected_fragments
    ], report
