"""DuckDB and SQLite e2e: an incremental model loads every row whatever its cursor column's type and grain."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlite._test_types import (
    CursorColumnTypeE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlite.helpers import (
    DUCKDB_FILE,
    SCHEMA,
    SQLITE_FILE,
    model_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

GRAINS: tuple[str, ...] = ("second", "minute", "hour", "day", "month", "year")
DUCKDB: str = f'database = "{DUCKDB_FILE}"'
SQLITE: str = f'path = "{SQLITE_FILE}"'


@pytest.mark.parametrize(
    "test_case",
    [
        CursorColumnTypeE2ETestCase(
            description="a DuckDB DATE cursor keeps the newest day",
            adapter="duckdb",
            connection=DUCKDB,
            column_type="DATE",
            rows=("1,2026-12-10", "2,2026-12-20"),
            later_row="3,2026-12-22",
            expected_first_ids=(1, 2),
            expected_later_ids=(1, 2, 3),
        ),
        CursorColumnTypeE2ETestCase(
            description="a DuckDB TIMESTAMP cursor keeps the newest second",
            adapter="duckdb",
            connection=DUCKDB,
            column_type="TIMESTAMP",
            rows=("1,2026-12-10 08:00:00", "2,2026-12-20 23:59:59"),
            later_row="3,2026-12-22 00:00:00",
            expected_first_ids=(1, 2),
            expected_later_ids=(1, 2, 3),
        ),
        CursorColumnTypeE2ETestCase(
            description="a DuckDB TIMESTAMPTZ cursor keeps the newest instant",
            adapter="duckdb",
            connection=DUCKDB,
            column_type="TIMESTAMPTZ",
            rows=("1,2026-12-10 08:00:00+00", "2,2026-12-20 23:59:59-08"),
            later_row="3,2026-12-22 00:00:00+05:30",
            expected_first_ids=(1, 2),
            expected_later_ids=(1, 2, 3),
        ),
        CursorColumnTypeE2ETestCase(
            description="a SQLite DATE cursor keeps the first and newest days",
            adapter="sqlite",
            connection=SQLITE,
            column_type="DATE",
            rows=("1,2026-12-10", "2,2026-12-20"),
            later_row="3,2026-12-22",
            expected_first_ids=(1, 2),
            expected_later_ids=(1, 2, 3),
        ),
        CursorColumnTypeE2ETestCase(
            description="a SQLite TIMESTAMP cursor keeps the newest second",
            adapter="sqlite",
            connection=SQLITE,
            column_type="TIMESTAMP",
            rows=("1,2026-12-10 08:00:00", "2,2026-12-20 23:59:59"),
            later_row="3,2026-12-22 00:00:00",
            expected_first_ids=(1, 2),
            expected_later_ids=(1, 2, 3),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cursor_column_when_building_incrementally_then_every_grain_loads_every_row(
    tmp_path: Path, test_case: CursorColumnTypeE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="cursor_columns",
        repo_files={
            "sqlbuild_project.toml": (
                f'name = "cursor_columns"\nadapter = "{test_case.adapter}"\ndefault_target = "dev"\n\n'
                f'[connection]\n{test_case.connection}\n\n[targets.dev]\nschema = "{SCHEMA}"\n'
            ),
            "sql/seeds/seeds.yml": (
                "seeds:\n  - name: orders\n    description: Orders.\n    columns:\n"
                "      - name: id\n        type: INTEGER\n"
                f"      - name: updated_at\n        type: {test_case.column_type}\n"
            ),
            "sql/seeds/orders.csv": "id,updated_at\n" + "\n".join(test_case.rows) + "\n",
            **{
                f"sql/models/orders_{grain}.sql": (
                    f"MODEL (description 'Orders by {grain}.', materialized incremental,\n"
                    "  incremental_strategy merge, unique_key [id], cursor updated_at,\n"
                    f"  cursor_type timestamp, cursor_grain {grain});\n\n"
                    'SELECT id, updated_at FROM __seed("orders")\n'
                )
                for grain in GRAINS
            },
        },
    )

    def loaded_ids() -> dict[str, tuple[int, ...]]:
        return {
            grain: _model_ids(adapter=test_case.adapter, project_dir=project_dir, grain=grain)
            for grain in GRAINS
        }

    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    assert loaded_ids() == dict.fromkeys(GRAINS, test_case.expected_first_ids)
    with (project_dir / "sql/seeds/orders.csv").open("a", encoding="utf-8") as orders:
        orders.write(test_case.later_row + "\n")
    later: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert later.returncode == 0, later.stdout + later.stderr
    assert loaded_ids() == dict.fromkeys(GRAINS, test_case.expected_later_ids)


def _model_ids(*, adapter: str, project_dir: Path, grain: str) -> tuple[int, ...]:
    """The ids the model built at `grain` holds, in order."""

    rows = model_rows(
        adapter=adapter, project_dir=project_dir, model=f"orders_{grain}", order_by="id"
    )
    return tuple(int(str(row[0])) for row in rows)
