"""Postgres E2E coverage: a cursor_start written with a UTC offset filters from that instant."""

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    OFFSET_CURSOR_START_IDS,
    offset_cursor_start_builds,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresOffsetCursorStartE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_postgres_project_toml,
    build_unique_schema_name,
    cleanup_postgres_schema,
    ensure_postgres_schema_ready,
    fetch_postgres_rows,
    relation_name,
)


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresOffsetCursorStartE2ETestCase(
            description="a -05:00 start loads from 08:00 UTC and a +05:00 start from 07:00 UTC",
            expected_ids=OFFSET_CURSOR_START_IDS,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_cursor_starts_with_utc_offsets_when_building_twice_on_postgres_then_each_model_loads_from_its_instant(
    test_case: PostgresOffsetCursorStartE2ETestCase,
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqb_offset_start")
    ensure_postgres_schema_ready(schema_name=schema_name, config=postgres_e2e_config)
    try:
        builds: tuple[subprocess.CompletedProcess[str], ...] = offset_cursor_start_builds(
            project_dir=tmp_path / "offset_cursor_start",
            project_toml=build_postgres_project_toml(
                project_name="offset_cursor_start",
                schema_name=schema_name,
                config=postgres_e2e_config,
            ),
        )
        assert [build.returncode for build in builds] == [0, 0], [
            build.stdout + build.stderr for build in builds
        ]
        loaded: dict[str, tuple[object, ...]] = {}
        for name in test_case.expected_ids:
            rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
                config=postgres_e2e_config,
                sql=(
                    f"SELECT id FROM {relation_name(schema_name=schema_name, name=name)} "
                    "ORDER BY seen_at, id"
                ),
            )
            loaded[name] = tuple(row[0] for row in rows)
    finally:
        cleanup_postgres_schema(schema_name=schema_name, config=postgres_e2e_config)

    assert loaded == test_case.expected_ids
