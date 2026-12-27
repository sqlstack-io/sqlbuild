"""DuckDB E2E coverage: a cursor_start written with a UTC offset filters from that instant."""

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    OffsetCursorStartE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    OFFSET_CURSOR_START_IDS,
    offset_cursor_start_builds,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import query_duckdb


@pytest.mark.parametrize(
    "test_case",
    [
        OffsetCursorStartE2ETestCase(
            description="a -05:00 start loads from 08:00 UTC and a +05:00 start from 07:00 UTC",
            expected_ids=OFFSET_CURSOR_START_IDS,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_cursor_starts_with_utc_offsets_when_building_twice_then_each_model_loads_from_its_instant(
    test_case: OffsetCursorStartE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "offset_cursor_start"
    builds: tuple[subprocess.CompletedProcess[str], ...] = offset_cursor_start_builds(
        project_dir=project_dir,
        project_toml=(
            'name = "offset_cursor_start"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "events.duckdb"\n'
        ),
    )

    assert [build.returncode for build in builds] == [0, 0], [
        build.stdout + build.stderr for build in builds
    ]
    loaded: dict[str, tuple[int, ...]] = {
        name: tuple(
            query_duckdb(
                db_path=project_dir / "events.duckdb",
                sql=f"SELECT list(id ORDER BY seen_at, id) FROM main.{name}",
            )[0][0]
        )
        for name in test_case.expected_ids
    }
    assert loaded == test_case.expected_ids
