"""Text dates keep the first day of a window and fail before an invalid replacement publishes."""

from __future__ import annotations

import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import TextCursorWindowTestCase
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_WINDOW: tuple[str, ...] = ("build", "--start-cursor", "2026-12-01", "--end-cursor", "2026-12-03")
_QUERY: str = 'SELECT o.order_id, o.ds FROM __ref("orders") AS o'
_MODEL: str = (
    "MODEL (description 'Daily orders.', materialized incremental,\n"
    "  incremental_strategy delete_insert, cursor ds, cursor_type timestamp, cursor_grain day,\n"
    "  cursor_format '{cursor_format}', cursor_inputs (orders ds));\n"
    "{query}\n"
)
_PROJECT: str = (
    'name = "shop"\nadapter = "duckdb"\n[connection]\ndatabase = "shop.duckdb"\n'
    '[defaults]\nmaterialized = "table"\n[scopes]\nenforce_placement = false\n'
    '[settings]\ntable_promotion_mode = "{promotion}"\n'
)


@pytest.mark.parametrize(
    "test_case",
    [
        TextCursorWindowTestCase(
            description="the first day and inclusive date end survive a replay with intrinsics",
            cursor_format="%Y-%m-%d",
            promotion="staged",
            query=_QUERY + " WHERE o.ds >= __cursor_start() AND o.ds < __cursor_end()",
            command=_WINDOW,
            expected_exit_code=0,
            expected_fragment="Completed successfully",
            expected_ids=(1, 2, 3),
        ),
        TextCursorWindowTestCase(
            description="unbounded intrinsics retain every date on full refresh",
            cursor_format="%Y-%m-%d",
            promotion="staged",
            query=_QUERY + " WHERE o.ds >= __cursor_start() AND o.ds < __cursor_end()",
            command=("build", "--full-refresh"),
            expected_exit_code=0,
            expected_fragment="Completed successfully",
            expected_ids=(0, 1, 2, 3, 4),
        ),
        TextCursorWindowTestCase(
            description="a backfill replaces its overlap and preserves later days",
            cursor_format="%Y-%m-%d",
            promotion="staged",
            query=_QUERY,
            command=("build", "--start-cursor", "2026-11-30", "--end-cursor", "2026-12-01"),
            expected_exit_code=0,
            expected_fragment="Completed successfully",
            expected_ids=(0, 1, 2, 3),
        ),
        TextCursorWindowTestCase(
            description="noon bounds exclude the start date and include the end date",
            cursor_format="%Y-%m-%d",
            promotion="staged",
            query=_QUERY,
            command=(
                "build",
                "--full-refresh",
                "--start-cursor",
                "2026-12-01T12:00:00",
                "--end-cursor",
                "2026-12-03T12:00:00",
            ),
            expected_exit_code=0,
            expected_fragment="Completed successfully",
            expected_ids=(2, 3),
        ),
        TextCursorWindowTestCase(
            description="an out-of-format value below the maximum cannot replace the target",
            cursor_format="%Y-%m-%d",
            promotion="staged",
            query=_QUERY + " UNION ALL SELECT 9, '12/02/2026'",
            command=(*_WINDOW, "--full-refresh"),
            expected_exit_code=1,
            expected_fragment="does not match cursor_format",
            expected_ids=(1, 2, 3),
        ),
        TextCursorWindowTestCase(
            description="immediate promotion fails during planning before changing the target",
            cursor_format="%Y-%m-%d",
            promotion="immediate",
            query=_QUERY,
            command=("plan",),
            expected_exit_code=1,
            expected_fragment="cursor_format requires staged table promotion",
            expected_ids=(1, 2, 3),
        ),
        TextCursorWindowTestCase(
            description="a month-first format fails before reading the target",
            cursor_format="%m/%d/%Y",
            promotion="staged",
            query=_QUERY,
            command=("plan",),
            expected_exit_code=1,
            expected_fragment="must sort chronologically as text",
            expected_ids=(1, 2, 3),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_text_dates_when_replaying_then_only_valid_windows_publish(
    tmp_path: Path, test_case: TextCursorWindowTestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files={
            "sqlbuild_project.toml": _PROJECT.format(promotion="staged"),
            "sql/models/orders.sql": (
                "MODEL (description 'Orders.');\n"
                "SELECT 0 AS order_id, '2026-11-30' AS ds\n"
                "UNION ALL SELECT 1, '2026-12-01' UNION ALL SELECT 2, '2026-12-02'\n"
                "UNION ALL SELECT 3, '2026-12-03' UNION ALL SELECT 4, '2026-12-04'\n"
            ),
            "sql/models/daily_orders.sql": _MODEL.format(cursor_format="%Y-%m-%d", query=_QUERY),
        },
    )
    first: subprocess.CompletedProcess[str] = run_sqb(command=_WINDOW, project_dir=project)
    assert first.returncode == 0, first.stdout + first.stderr
    (project / "sqlbuild_project.toml").write_text(
        _PROJECT.format(promotion=test_case.promotion), encoding="utf-8"
    )
    (project / "sql/models/daily_orders.sql").write_text(
        _MODEL.format(cursor_format=test_case.cursor_format, query=test_case.query),
        encoding="utf-8",
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.command, project_dir=project
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    assert test_case.expected_fragment in output, output
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project / "shop.duckdb", sql="SELECT order_id FROM daily_orders ORDER BY order_id"
    )
    assert tuple(row[0] for row in rows) == test_case.expected_ids
