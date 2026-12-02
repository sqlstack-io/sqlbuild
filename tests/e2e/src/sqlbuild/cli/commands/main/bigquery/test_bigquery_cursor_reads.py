from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.bigquery._test_types import (
    BigQueryCursorReadE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.bigquery.helpers import (
    build_bigquery_cursor_project_files,
    build_bigquery_project_toml,
    cleanup_bigquery_dataset,
    execute_bigquery_sql,
    fetch_bigquery_rows,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.bigquery.helpers import build_unique_dataset_name


@pytest.mark.parametrize(
    "test_case",
    [
        BigQueryCursorReadE2ETestCase(
            description="reads source and target cursor bounds on bigquery",
            expected_rows=((1, 1), (2, 1), (3, 1)),
            expected_absent_fragments=(
                "Failed cursor bounds",
                "could not read the cursor",
                "S302",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_cursor_incrementals_when_building_twice_on_bigquery_then_bounds_are_read(
    tmp_path: Path,
    test_case: BigQueryCursorReadE2ETestCase,
) -> None:
    dataset_name: str = build_unique_dataset_name(prefix="sqlbuild_cursor_reads")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="bigquery_cursor_reads",
        repo_files=build_bigquery_cursor_project_files(
            project_toml=build_bigquery_project_toml(
                project_name="bigquery_cursor_reads", dataset_name=dataset_name
            ),
            dataset_name=dataset_name,
        ),
    )
    raw_events: str = relation_name(dataset_name=dataset_name, name="raw_events")

    try:
        execute_bigquery_sql(
            dataset_name=dataset_name,
            sql=(
                f"CREATE TABLE {raw_events} AS "
                "SELECT 1 AS event_id, TIMESTAMP '2026-01-01 10:00:00' AS updated_at "
                "UNION ALL SELECT 2, TIMESTAMP '2026-01-02 10:00:00'"
            ),
        )
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        execute_bigquery_sql(
            dataset_name=dataset_name,
            sql=f"INSERT INTO {raw_events} VALUES (3, TIMESTAMP '2026-01-03 10:00:00')",
        )
        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        output: str = first.stdout + first.stderr + second.stdout + second.stderr

        assert (first.returncode, second.returncode) == (0, 0), output
        assert {
            fragment: fragment in output for fragment in test_case.expected_absent_fragments
        } == dict.fromkeys(test_case.expected_absent_fragments, False)
        assert tuple(
            fetch_bigquery_rows(
                dataset_name=dataset_name,
                sql=(
                    "SELECT event_id, COUNT(*) FROM "
                    f"{relation_name(dataset_name=dataset_name, name=model)} "
                    "GROUP BY event_id ORDER BY event_id"
                ),
            )
            for model in ("events_from_source", "events_from_view")
        ) == (test_case.expected_rows, test_case.expected_rows)
    finally:
        cleanup_bigquery_dataset(dataset_name=dataset_name)
