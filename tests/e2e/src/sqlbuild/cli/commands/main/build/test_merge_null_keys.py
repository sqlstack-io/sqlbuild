"""DuckDB E2E coverage: a merge refuses staged rows whose unique key holds a NULL."""

from __future__ import annotations

import subprocess
from pathlib import Path
from textwrap import dedent

import duckdb
import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    NullMergeKeyBuildE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": 'name = "merge_keys"\nadapter = "duckdb"\n\n'
    '[connection]\ndatabase = "merge_keys.duckdb"\n',
    "sql/sources/raw.yml": dedent(
        """
        sources:
          - name: raw_shipments
            description: Shipment updates.
            schema: main
            table: raw_shipments
        """
    ).strip()
    + "\n",
    "sql/models/shipments.sql": dedent(
        """
        MODEL (description "Latest status per order and shipment.",
          materialized incremental,
          incremental_strategy merge,
          unique_key [order_ref, shipment_id],
        );

        SELECT order_ref, shipment_id, status FROM __source("raw_shipments")
        """
    ).strip()
    + "\n",
}
_BUILD: tuple[str, ...] = ("--no-color", "build")


@pytest.mark.parametrize(
    "test_case",
    [
        NullMergeKeyBuildE2ETestCase(
            description="a later build with a NULL order is refused and leaves the table as it was",
            initial_rows="('O-1', 'S-1', 'packed')",
            loaded_rows="('O-1', 'S-1', 'shipped'), (NULL, 'S-2', 'packed')",
            expected_second_exit_code=1,
            expected_second_fragments=(
                "R014",
                "model 'shipments' produced 1 rows with a NULL unique_key (order_ref in 1 rows)",
                "No rows from this replay were written",
            ),
            expected_rows=(("O-1", "S-1", "packed"),),
        ),
        NullMergeKeyBuildE2ETestCase(
            description="a full refresh with a NULL shipment is refused and keeps the table",
            initial_rows="('O-1', 'S-1', 'packed')",
            loaded_rows="('O-1', 'S-1', 'shipped'), ('O-2', NULL, 'packed')",
            expected_second_exit_code=1,
            expected_second_fragments=(
                "R014",
                "model 'shipments' produced 1 rows with a NULL unique_key (shipment_id in 1 rows)",
                "No rows from this build were written",
            ),
            expected_rows=(("O-1", "S-1", "packed"),),
            second_command=("--no-color", "build", "--full-refresh"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_merge_model_when_a_build_stages_a_null_key_then_it_is_refused_before_writing(
    test_case: NullMergeKeyBuildE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="merge_keys", repo_files=_PROJECT_FILES
    )
    db_path: Path = project_dir / "merge_keys.duckdb"
    with duckdb.connect(str(db_path)) as connection:
        connection.execute(
            "CREATE TABLE main.raw_shipments (order_ref VARCHAR, shipment_id VARCHAR, status VARCHAR)"
        )
        connection.execute(f"INSERT INTO main.raw_shipments VALUES {test_case.initial_rows}")

    first: subprocess.CompletedProcess[str] = run_sqb(command=_BUILD, project_dir=project_dir)
    assert first.returncode == 0, first.stdout + first.stderr

    with duckdb.connect(str(db_path)) as connection:
        connection.execute("DELETE FROM main.raw_shipments")
        connection.execute(f"INSERT INTO main.raw_shipments VALUES {test_case.loaded_rows}")

    second: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.second_command, project_dir=project_dir
    )
    output: str = second.stdout + second.stderr
    assert second.returncode == test_case.expected_second_exit_code, output
    fragment: str
    for fragment in test_case.expected_second_fragments:
        assert fragment in output, output
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=db_path,
        sql="SELECT order_ref, shipment_id, status FROM main.shipments ORDER BY shipment_id DESC",
    )
    assert tuple(rows) == test_case.expected_rows, output
