"""A bounded load of a DATE-cursor loader into Postgres replaces exactly the window's rows."""

from __future__ import annotations

import datetime
import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.load.helpers import (
    LOADER_CALLS_FILE,
    build_cursor_bounds_project_files,
    declared_cursor_columns,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresLoaderCursorBoundsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_postgres_project_toml,
    build_unique_schema_name,
    cleanup_postgres_schema,
    ensure_postgres_schema_ready,
    fetch_postgres_rows,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresLoaderCursorBoundsE2ETestCase(
            description="a DATE cursor's window replaces its dates, the end excluded",
            bounds=("--start-cursor", "2026-01-02", "--end-cursor", "2026-01-05"),
            expected_calls=(
                "None None",
                "datetime.date(2026, 1, 2) datetime.date(2026, 1, 5)",
            ),
            expected_rows=tuple(
                (datetime.date(2026, 1, day), mark)
                for day, mark in enumerate(
                    ("full", "bounded", "bounded", "bounded", "full", "full"), start=1
                )
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_date_cursor_loader_when_loading_a_date_window_into_postgres_then_it_loads_it(
    tmp_path: Path,
    test_case: PostgresLoaderCursorBoundsE2ETestCase,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqb_cursor_bounds")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="cursor_bounds",
        repo_files=build_cursor_bounds_project_files(
            columns=declared_cursor_columns(cursor_type="DATE"),
            values="[datetime.date(2026, 1, day) for day in range(1, 7)]",
        ),
    )
    (project_dir / "sqlbuild_project.toml").write_text(
        build_postgres_project_toml(
            project_name="cursor_bounds", schema_name=schema_name, config=postgres_e2e_config
        ),
        encoding="utf-8",
    )
    ensure_postgres_schema_ready(schema_name=schema_name, config=postgres_e2e_config)

    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "load"), project_dir=project_dir
        )
        bounded: subprocess.CompletedProcess[str] = run_sqb(
            command=(
                "--no-color",
                "load",
                "--start-cursor",
                "2026-01-02",
                "--end-cursor",
                "2026-01-05",
            ),
            project_dir=project_dir,
        )
        rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            config=postgres_e2e_config,
            sql=(
                "SELECT sale_key, pass FROM "
                f"{relation_name(schema_name=schema_name, name='raw_sales')} ORDER BY sale_key"
            ),
        )

        assert first.returncode == 0, first.stdout + first.stderr
        assert bounded.returncode == 0, bounded.stdout + bounded.stderr
        assert "rows=3" in bounded.stdout + bounded.stderr
        calls: list[str] = (project_dir / LOADER_CALLS_FILE).read_text().splitlines()
        assert tuple(calls) == test_case.expected_calls
        assert rows == test_case.expected_rows
    finally:
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
