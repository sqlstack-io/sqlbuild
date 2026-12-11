"""Real-warehouse e2e: a failed ClickHouse microbatch full refresh leaves the live history adopted."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import build_succeeds
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseRebuildGapE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    build_unique_schema_name,
    cleanup_clickhouse_schema,
    create_clickhouse_schema,
    described_microbatch_project_files,
    execute_clickhouse_sql,
    fetch_clickhouse_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

# The window the live history loses, as a concurrent run that failed it leaves it.
_HOLE_START: str = "2026-01-01T01:00:00"


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseRebuildGapE2ETestCase(
            description="a full refresh failing its audit leaves the live history and its gap adopted",
            expected_outcome=(False, True, True, True),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_history_gap_when_a_full_refresh_fails_then_the_next_build_recomputes_it(
    test_case: ClickHouseRebuildGapE2ETestCase,
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_rebuild_gap")
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="microbatch_comments",
        repo_files=described_microbatch_project_files(
            schema_name=schema_name,
            config=clickhouse_e2e_config,
            id_settings='description "Order id.", audits [not_null]',
        ),
    )
    try:
        execute_clickhouse_sql(
            config=clickhouse_e2e_config,
            statements=(
                f"CREATE TABLE {schema_name}.raw_events (id Nullable(Int64), "
                "event_time DateTime, payload String) ENGINE = MergeTree ORDER BY event_time",
                f"INSERT INTO {schema_name}.raw_events VALUES (1, '2026-01-01 00:30:00', 'a'), "
                "(2, '2026-01-01 01:30:00', 'b'), (3, '2026-01-01 02:30:00', 'c'), "
                "(4, '2026-01-01 03:30:00', 'd')",
            ),
        )
        build_succeeds(project_dir)
        previous: object = fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql=(
                f"SELECT DISTINCT physical_generation_id FROM {schema_name}._sqlbuild_microbatches "
                "WHERE physical_generation_id NOT LIKE 'rebuild:%'"
            ),
        )[0][0]
        execute_clickhouse_sql(
            config=clickhouse_e2e_config,
            statements=(
                f"ALTER TABLE {schema_name}._sqlbuild_microbatches DELETE WHERE "
                f"partition_start = '{_HOLE_START}' SETTINGS mutations_sync = 2",
                f"ALTER TABLE {schema_name}.orders DELETE WHERE id = 2 SETTINGS mutations_sync = 2",
                f"INSERT INTO {schema_name}.raw_events VALUES (NULL, '2026-01-01 03:45:00', 'x')",
            ),
        )
        attempt: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build", "--full-refresh"), project_dir=project_dir
        )
        execute_clickhouse_sql(
            config=clickhouse_e2e_config,
            statements=(
                f"ALTER TABLE {schema_name}.raw_events DELETE WHERE id IS NULL "
                "SETTINGS mutations_sync = 2",
                f"INSERT INTO {schema_name}.raw_events VALUES (5, '2026-01-01 04:30:00', 'e')",
            ),
        )
        build_succeeds(project_dir)

        last_run, written = fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql=(
                "SELECT execution_run_id, physical_generation_id FROM "
                f"{schema_name}._sqlbuild_microbatches WHERE record_type = 'partition_completion' "
                "ORDER BY created_at DESC, event_id DESC LIMIT 1"
            ),
        )[0]
        recomputed: object = fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql=(
                f"SELECT count() > 0 FROM {schema_name}._sqlbuild_microbatches "
                f"WHERE record_type = 'partition_completion' AND partition_start = '{_HOLE_START}' "
                f"AND execution_run_id = '{last_run}'"
            ),
        )[0][0]
        hole_row: object = fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql=f"SELECT count() > 0 FROM {schema_name}.orders WHERE id = 2",
        )[0][0]

        assert (
            attempt.returncode == 0,
            written == previous,
            bool(recomputed),
            bool(hole_row),
        ) == test_case.expected_outcome, attempt.stdout + attempt.stderr
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema_name)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
