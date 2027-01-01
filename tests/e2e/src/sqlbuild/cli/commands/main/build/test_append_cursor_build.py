"""E2E regression tests for append cursor rerun behavior."""

from __future__ import annotations

import json
import shutil
from pathlib import Path
from textwrap import dedent

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    AppendCursorBuildE2ETestCase,
    EmptyFloorRefreshE2ETestCase,
    FormatChangeRefreshE2ETestCase,
    FullRefreshCursorFloorE2ETestCase,
    FullRefreshFloorPlanE2ETestCase,
    HandFilteredCursorE2ETestCase,
    RaisedCursorFloorE2ETestCase,
    TimestampCursorBuildOverrideE2ETestCase,
    UntypedCursorOverrideSelectionE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_HAND_FILTERED_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/hand_filtered_cursor"
_CURSOR_FLOOR_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/full_refresh_cursor_floor"
_EVENTS_FROM_FLOOR: tuple[tuple[int, int, int], ...] = ((3, 30, 300), (4, 40, 400))
_ALL_ORDERS: tuple[tuple[int, int], ...] = ((1, 10), (2, 20), (3, 30))
_SUB_SECOND_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/sub_second_append_cursor"
_SUB_SECOND_FIXTURE_FILES: tuple[str, ...] = (
    "sql/sources/raw.yml",
    "sql/models/order_copies.sql",
    "sql/models/orders.sql",
    "sql/models/orders_from_source.sql",
)
_MIXED_CURSOR_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": dedent(
        """
        name = "mixed_cursor_project"
        adapter = "duckdb"

        [connection]
        database = "mixed_cursor.duckdb"
        """
    ).strip()
    + "\n",
    "sql/seeds/raw_orders.csv": "id,ordered_at\n1,2026-01-01 00:00:00\n2,2026-01-01 01:00:00\n",
    "sql/seeds/raw_orders.yml": dedent(
        """
        seeds:
          - name: raw_orders
            description: Raw orders.
            columns:
              - name: id
                type: INTEGER
              - name: ordered_at
                type: TIMESTAMP
        """
    ).strip()
    + "\n",
    "sql/models/orders.sql": dedent(
        """
        MODEL (description "Orders by timestamp cursor.",
          materialized incremental,
          incremental_strategy append,
          cursor ordered_at,
          cursor_type timestamp,
          cursor_grain second,
        );

        SELECT id, ordered_at
        FROM __seed("raw_orders")
        """
    ).strip()
    + "\n",
    "sql/models/order_ids.sql": dedent(
        """
        MODEL (description "Orders by integer cursor.",
          materialized incremental,
          incremental_strategy append,
          cursor id,
          cursor_type integer,
        );

        SELECT id FROM __seed("raw_orders")
        """
    ).strip()
    + "\n",
}


@pytest.mark.parametrize(
    "test_case",
    [
        AppendCursorBuildE2ETestCase(
            description=(
                "default inclusive append cursor rerun duplicates boundary row "
                "and captures late same-timestamp row"
            ),
            repo_files={
                "sqlbuild_project.toml": dedent(
                    """

                name = "append_cursor_project"

                adapter = "duckdb"



                [connection]

                database = "append_cursor.duckdb"



                [defaults]

                materialized = "table"

                    """
                ).strip()
                + "\n",
                "sql/sources/raw.yml": dedent(
                    """
                    sources:
                      - name: raw_orders
                        description: Test source raw_orders.
                        schema: main
                        table: raw_orders
                    """
                ).strip()
                + "\n",
                "sql/models/orders.sql": dedent(
                    """
                    MODEL (description "Test model orders.",
                      materialized incremental,
                      incremental_strategy append,
                      cursor ordered_at,
                      cursor_type timestamp,
                      cursor_grain second,
                    );

                    SELECT id, ordered_at
                    FROM __source("raw_orders")
                    """
                ).strip()
                + "\n",
            },
            initial_seed_sql=dedent(
                """
                CREATE TABLE main.raw_orders (id INTEGER, ordered_at TIMESTAMP);

                INSERT INTO main.raw_orders VALUES
                  (1, '2026-01-01 00:00:00'),
                  (2, '2026-01-01 01:00:00');
                """
            ).strip(),
            mutation_sql=(
                "INSERT INTO main.raw_orders VALUES (3, '2026-01-01 01:00:00')",
                "INSERT INTO main.raw_orders VALUES (4, '2026-01-01 02:00:00')",
            ),
            command=("--no-color", "build"),
            expected_exit_code=0,
            expected_runtime_sql_fragment=(
                "WHERE ordered_at >= TIMESTAMP '2026-01-01 01:00:00' "
                "AND ordered_at < TIMESTAMP '2026-01-01T02:00:01'"
            ),
            expected_query_results=(
                (
                    (
                        "SELECT id, CAST(ordered_at AS VARCHAR) "
                        "FROM main.orders ORDER BY id, ordered_at"
                    ),
                    (
                        (1, "2026-01-01 00:00:00"),
                        (2, "2026-01-01 01:00:00"),
                        (2, "2026-01-01 01:00:00"),
                        (3, "2026-01-01 01:00:00"),
                        (4, "2026-01-01 02:00:00"),
                    ),
                ),
            ),
        ),
        AppendCursorBuildE2ETestCase(
            description=("aliased append cursor rerun starts at the aliased table's watermark"),
            repo_files={
                "sqlbuild_project.toml": dedent(
                    """

                name = "append_cursor_project"

                adapter = "duckdb"



                [connection]

                database = "append_cursor.duckdb"



                [defaults]

                materialized = "table"

                    """
                ).strip()
                + "\n",
                "sql/sources/raw.yml": dedent(
                    """
                    sources:
                      - name: raw_orders
                        description: Test source raw_orders.
                        schema: main
                        table: raw_orders
                    """
                ).strip()
                + "\n",
                "sql/models/orders.sql": dedent(
                    """
                    MODEL (description "Test model orders.",
                      materialized incremental,
                      incremental_strategy append,
                      cursor ordered_at,
                      cursor_type timestamp,
                      cursor_grain second,
                      alias orders_log,
                    );

                    SELECT id, ordered_at
                    FROM __source("raw_orders")
                    """
                ).strip()
                + "\n",
            },
            initial_seed_sql=dedent(
                """
                CREATE TABLE main.raw_orders (id INTEGER, ordered_at TIMESTAMP);

                INSERT INTO main.raw_orders VALUES
                  (1, '2026-01-01 00:00:00'),
                  (2, '2026-01-01 01:00:00');
                """
            ).strip(),
            mutation_sql=(
                "INSERT INTO main.raw_orders VALUES (3, '2026-01-01 01:00:00')",
                "INSERT INTO main.raw_orders VALUES (4, '2026-01-01 02:00:00')",
            ),
            command=("--no-color", "build"),
            expected_exit_code=0,
            expected_runtime_sql_fragment=(
                "WHERE ordered_at >= TIMESTAMP '2026-01-01 01:00:00' "
                "AND ordered_at < TIMESTAMP '2026-01-01T02:00:01'"
            ),
            expected_query_results=(
                (
                    (
                        "SELECT id, CAST(ordered_at AS VARCHAR) "
                        "FROM main.orders_log ORDER BY id, ordered_at"
                    ),
                    (
                        (1, "2026-01-01 00:00:00"),
                        (2, "2026-01-01 01:00:00"),
                        (2, "2026-01-01 01:00:00"),
                        (3, "2026-01-01 01:00:00"),
                        (4, "2026-01-01 02:00:00"),
                    ),
                ),
            ),
        ),
        AppendCursorBuildE2ETestCase(
            description=(
                "exclusive append cursor first build keeps the earliest rows "
                "and rerun skips the boundary row"
            ),
            repo_files={
                "sqlbuild_project.toml": dedent(
                    """

                name = "append_cursor_project"

                adapter = "duckdb"



                [connection]

                database = "append_cursor.duckdb"



                [defaults]

                materialized = "table"

                    """
                ).strip()
                + "\n",
                "sql/sources/raw.yml": dedent(
                    """
                    sources:
                      - name: raw_orders
                        description: Test source raw_orders.
                        schema: main
                        table: raw_orders
                    """
                ).strip()
                + "\n",
                "sql/models/orders.sql": dedent(
                    """
                    MODEL (description "Test model orders.",
                      materialized incremental,
                      incremental_strategy append,
                      cursor ordered_at,
                      cursor_type timestamp,
                      cursor_grain second,
                      append_cursor_inclusive false,
                    );

                    SELECT id, ordered_at
                    FROM __source("raw_orders")
                    """
                ).strip()
                + "\n",
            },
            initial_seed_sql=dedent(
                """
                CREATE TABLE main.raw_orders (id INTEGER, ordered_at TIMESTAMP);

                INSERT INTO main.raw_orders VALUES
                  (1, '2026-01-01 00:00:00'),
                  (2, '2026-01-01 01:00:00');
                """
            ).strip(),
            mutation_sql=(
                "INSERT INTO main.raw_orders VALUES (3, '2026-01-01 01:00:00')",
                "INSERT INTO main.raw_orders VALUES (4, '2026-01-01 02:00:00')",
            ),
            command=("--no-color", "build"),
            expected_exit_code=0,
            expected_runtime_sql_fragment=(
                "WHERE ordered_at > TIMESTAMP '2026-01-01 01:00:00' "
                "AND ordered_at < TIMESTAMP '2026-01-01T02:00:01'"
            ),
            expected_query_results=(
                (
                    (
                        "SELECT id, CAST(ordered_at AS VARCHAR) "
                        "FROM main.orders ORDER BY id, ordered_at"
                    ),
                    (
                        (1, "2026-01-01 00:00:00"),
                        (2, "2026-01-01 01:00:00"),
                        (4, "2026-01-01 02:00:00"),
                    ),
                ),
            ),
        ),
        AppendCursorBuildE2ETestCase(
            description=(
                "exclusive append cursor keeps the earliest rows when the table exists without rows"
            ),
            repo_files={
                "sqlbuild_project.toml": dedent(
                    """

                name = "append_cursor_project"

                adapter = "duckdb"



                [connection]

                database = "append_cursor.duckdb"



                [defaults]

                materialized = "table"

                    """
                ).strip()
                + "\n",
                "sql/sources/raw.yml": dedent(
                    """
                    sources:
                      - name: raw_orders
                        description: Test source raw_orders.
                        schema: main
                        table: raw_orders
                    """
                ).strip()
                + "\n",
                "sql/models/orders.sql": dedent(
                    """
                    MODEL (description "Test model orders.",
                      materialized incremental,
                      incremental_strategy append,
                      cursor ordered_at,
                      cursor_type timestamp,
                      cursor_grain second,
                      append_cursor_inclusive false,
                    );

                    SELECT id, ordered_at
                    FROM __source("raw_orders")
                    """
                ).strip()
                + "\n",
            },
            initial_seed_sql=dedent(
                """
                CREATE TABLE main.raw_orders (id INTEGER, ordered_at TIMESTAMP);
                """
            ).strip(),
            mutation_sql=(
                "INSERT INTO main.raw_orders VALUES (1, '2026-01-01 00:00:00')",
                "INSERT INTO main.raw_orders VALUES (2, '2026-01-01 01:00:00')",
            ),
            command=("--no-color", "build"),
            expected_exit_code=0,
            expected_runtime_sql_fragment=(
                "WHERE ordered_at >= TIMESTAMP '2026-01-01 00:00:00' "
                "AND ordered_at < TIMESTAMP '2026-01-01T01:00:01'"
            ),
            expected_query_results=(
                (
                    (
                        "SELECT id, CAST(ordered_at AS VARCHAR) "
                        "FROM main.orders ORDER BY id, ordered_at"
                    ),
                    (
                        (1, "2026-01-01 00:00:00"),
                        (2, "2026-01-01 01:00:00"),
                    ),
                ),
            ),
        ),
        AppendCursorBuildE2ETestCase(
            description=(
                "first build keeps rows with a NULL integer cursor and reruns leave new ones out"
            ),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "append_cursor_project"\nadapter = "duckdb"\n\n'
                    '[connection]\ndatabase = "append_cursor.duckdb"\n'
                ),
                "sql/sources/raw.yml": dedent(
                    """
                    sources:
                      - name: raw_orders
                        description: Test source raw_orders.
                        schema: main
                        table: raw_orders
                    """
                ).strip()
                + "\n",
                "sql/models/orders.sql": dedent(
                    """
                    MODEL (description "Test model orders.",
                      materialized incremental,
                      incremental_strategy append,
                      cursor id,
                      cursor_type integer,
                    );

                    SELECT id, status
                    FROM __source("raw_orders")
                    """
                ).strip()
                + "\n",
            },
            initial_seed_sql=(
                "CREATE TABLE main.raw_orders (id INTEGER, status VARCHAR); "
                "INSERT INTO main.raw_orders VALUES (-3, 'placed'), (2, 'paid'), (NULL, 'held')"
            ),
            mutation_sql=("INSERT INTO main.raw_orders VALUES (5, 'shipped'), (NULL, 'lost')",),
            command=("--no-color", "build"),
            expected_exit_code=0,
            expected_runtime_sql_fragment="WHERE id >= 2 AND id < 6)",
            expected_query_results=(
                (
                    "SELECT id, status FROM main.orders ORDER BY status, id",
                    (
                        (None, "held"),
                        (2, "paid"),
                        (2, "paid"),
                        (-3, "placed"),
                        (5, "shipped"),
                    ),
                ),
            ),
        ),
        AppendCursorBuildE2ETestCase(
            description=(
                "keyless delete_insert first build leaves out rows with a NULL cursor it would refuse"
            ),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "append_cursor_project"\nadapter = "duckdb"\n\n'
                    '[connection]\ndatabase = "append_cursor.duckdb"\n'
                ),
                "sql/sources/raw.yml": dedent(
                    """
                    sources:
                      - name: raw_orders
                        description: Test source raw_orders.
                        schema: main
                        table: raw_orders
                    """
                ).strip()
                + "\n",
                "sql/models/orders.sql": dedent(
                    """
                    MODEL (description "Test model orders.",
                      materialized incremental,
                      incremental_strategy delete_insert,
                      cursor id,
                      cursor_type integer,
                      cursor_start 1,
                    );

                    SELECT id, status
                    FROM __source("raw_orders")
                    """
                ).strip()
                + "\n",
            },
            initial_seed_sql=(
                "CREATE TABLE main.raw_orders (id INTEGER, status VARCHAR); "
                "INSERT INTO main.raw_orders VALUES (1, 'placed'), (2, 'paid'), (NULL, 'held')"
            ),
            mutation_sql=("INSERT INTO main.raw_orders VALUES (5, 'shipped')",),
            command=("--no-color", "build"),
            expected_exit_code=0,
            expected_runtime_sql_fragment="WHERE id >= 2 AND id < 6)",
            expected_query_results=(
                (
                    "SELECT id, status FROM main.orders ORDER BY id",
                    ((1, "placed"), (2, "paid"), (5, "shipped")),
                ),
            ),
        ),
        AppendCursorBuildE2ETestCase(
            description=(
                "exclusive append cursor keeps a sub-second boundary row once "
                "and loads a later row in the same second"
            ),
            repo_files={
                "sqlbuild_project.toml": (
                    'name = "append_cursor_project"\nadapter = "duckdb"\n\n'
                    '[connection]\ndatabase = "append_cursor.duckdb"\n'
                ),
                **{
                    path: (_SUB_SECOND_FIXTURE / path).read_text(encoding="utf-8")
                    for path in _SUB_SECOND_FIXTURE_FILES
                },
            },
            initial_seed_sql=(
                "CREATE TABLE main.raw_orders (id INTEGER, ordered_at TIMESTAMP); "
                "INSERT INTO main.raw_orders VALUES (1, '2026-01-01 00:00:00.5')"
            ),
            mutation_sql=("INSERT INTO main.raw_orders VALUES (2, '2026-01-01 00:00:00.7')",),
            command=("--no-color", "build"),
            expected_exit_code=0,
            expected_runtime_sql_fragment="ordered_at > TIMESTAMP '2026-01-01T00:00:00.500000'",
            expected_query_results=tuple(
                (
                    f"SELECT id, CAST(ordered_at AS VARCHAR) FROM main.{table} ORDER BY id",
                    ((1, "2026-01-01 00:00:00.5"), (2, "2026-01-01 00:00:00.7")),
                )
                for table in ("orders", "orders_from_source")
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_append_cursor_project_when_rerunning_build_then_boundary_behavior_matches_expected(
    test_case: AppendCursorBuildE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="append_cursor_project",
        repo_files=test_case.repo_files,
    )
    db_path: Path = project_dir / "append_cursor.duckdb"

    import duckdb

    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(db_path))
    connection.execute(test_case.initial_seed_sql)
    connection.close()

    first_result: object = run_sqb(command=test_case.command, project_dir=project_dir)
    assert first_result.returncode == test_case.expected_exit_code, (
        first_result.stdout + first_result.stderr
    )

    connection = duckdb.connect(str(db_path))
    statement: str
    for statement in test_case.mutation_sql:
        connection.execute(statement)
    connection.close()

    second_result: object = run_sqb(command=test_case.command, project_dir=project_dir)
    assert second_result.returncode == test_case.expected_exit_code, (
        second_result.stdout + second_result.stderr
    )

    runtime_sql: str = (project_dir / "target" / "run" / "sql" / "models" / "orders.sql").read_text(
        encoding="utf-8"
    )
    assert test_case.expected_runtime_sql_fragment in runtime_sql

    query: str
    expected_rows: tuple[tuple[object, ...], ...]
    for query, expected_rows in test_case.expected_query_results:
        actual_rows: list[tuple[object, ...]] = query_duckdb(db_path=db_path, sql=query)
        assert tuple(tuple(row) for row in actual_rows) == expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        HandFilteredCursorE2ETestCase(
            description="a first build under a > filter keeps the update at the smallest cursor",
            comparison=">",
            command=("--no-color", "build"),
            expected_rows=_ALL_ORDERS,
        ),
        HandFilteredCursorE2ETestCase(
            description="a full refresh under a > filter keeps every update",
            comparison=">",
            command=("--no-color", "build", "--full-refresh"),
            expected_rows=_ALL_ORDERS,
        ),
        HandFilteredCursorE2ETestCase(
            description="a first build under a >= filter keeps every update",
            comparison=">=",
            command=("--no-color", "build"),
            expected_rows=_ALL_ORDERS,
        ),
        HandFilteredCursorE2ETestCase(
            description="a keyless delete_insert's first build under a > filter keeps every update",
            comparison=">",
            command=("--no-color", "build"),
            expected_rows=_ALL_ORDERS,
            config_edit=(
                "incremental_strategy merge,\n  unique_key [order_id],",
                "incremental_strategy delete_insert,",
            ),
        ),
        HandFilteredCursorE2ETestCase(
            description="a first build with cursor_start keeps the updates after it",
            comparison=">",
            command=("--no-color", "build"),
            expected_rows=((2, 20), (3, 30)),
            config_edit=("cursor_type integer,", "cursor_type integer,\n  cursor_start 15,"),
        ),
        HandFilteredCursorE2ETestCase(
            description="a full refresh with cursor_start keeps the updates after it",
            comparison=">",
            command=("--no-color", "build", "--full-refresh"),
            expected_rows=((2, 20), (3, 30)),
            config_edit=("cursor_type integer,", "cursor_type integer,\n  cursor_start 15,"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_hand_filtered_cursor_when_building_its_table_then_the_filter_reads_from_the_start(
    test_case: HandFilteredCursorE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "hand_filtered_cursor"
    shutil.copytree(_HAND_FILTERED_FIXTURE, project_dir)
    model: Path = project_dir / "sql/models/latest_orders.sql"
    sql: str = model.read_text().replace(
        "updated_at > __cursor_start()", f"updated_at {test_case.comparison} __cursor_start()"
    )
    _ = model.write_text(sql.replace(*test_case.config_edit))

    build: object = run_sqb(command=test_case.command, project_dir=project_dir)

    output: str = build.stdout + build.stderr
    assert build.returncode == 0, output
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "shop.duckdb",
        sql="SELECT order_id, updated_at FROM main.latest_orders ORDER BY order_id",
    )
    assert tuple(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        FullRefreshCursorFloorE2ETestCase(
            description="an append full refresh keeps the cursor_start floor",
            model="appended_events",
            expected_rows=_EVENTS_FROM_FLOOR,
        ),
        FullRefreshCursorFloorE2ETestCase(
            description="a merge full refresh keeps the cursor_start floor",
            model="merged_events",
            expected_rows=_EVENTS_FROM_FLOOR,
        ),
        FullRefreshCursorFloorE2ETestCase(
            description="a delete_insert full refresh keeps the cursor_start floor",
            model="replaced_events",
            expected_rows=_EVENTS_FROM_FLOOR,
        ),
        FullRefreshCursorFloorE2ETestCase(
            description="an exclusive append full refresh keeps the cursor_start floor",
            model="resumed_events",
            expected_rows=_EVENTS_FROM_FLOOR,
        ),
        FullRefreshCursorFloorE2ETestCase(
            description="an append full refresh of the model alone keeps the cursor_start floor",
            model="appended_events",
            expected_rows=_EVENTS_FROM_FLOOR,
            selection=("--select", "appended_events"),
        ),
        FullRefreshCursorFloorE2ETestCase(
            description="a merge full refresh of the model alone keeps the cursor_start floor",
            model="merged_events",
            expected_rows=_EVENTS_FROM_FLOOR,
            selection=("--select", "merged_events"),
        ),
        FullRefreshCursorFloorE2ETestCase(
            description="a delete_insert full refresh of the model alone keeps the cursor_start floor",
            model="replaced_events",
            expected_rows=_EVENTS_FROM_FLOOR,
            selection=("--select", "replaced_events"),
        ),
        FullRefreshCursorFloorE2ETestCase(
            description="an exclusive append full refresh of the model alone keeps the cursor_start floor",
            model="resumed_events",
            expected_rows=_EVENTS_FROM_FLOOR,
            selection=("--select", "resumed_events"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cursor_start_floor_when_full_refreshing_then_rows_before_it_stay_out(
    test_case: FullRefreshCursorFloorE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = tmp_path / "full_refresh_cursor_floor"
    shutil.copytree(_CURSOR_FLOOR_FIXTURE, project_dir)
    first: object = run_sqb(command=("--no-color", "build"), project_dir=project_dir)
    assert first.returncode == 0, first.stdout + first.stderr

    refresh: object = run_sqb(
        command=("--no-color", "build", "--full-refresh", *test_case.selection),
        project_dir=project_dir,
    )

    output: str = refresh.stdout + refresh.stderr
    assert refresh.returncode == 0, output
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "shop.duckdb",
        sql=f"SELECT order_id, event_id, amount FROM main.{test_case.model} ORDER BY order_id",
    )
    assert tuple(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        EmptyFloorRefreshE2ETestCase(
            description="every strategy rebuilds its table empty", expected_counts=(0, 0, 0, 0)
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cursor_start_floor_when_full_refreshing_empty_inputs_then_each_table_rebuilds_empty(
    test_case: EmptyFloorRefreshE2ETestCase, tmp_path: Path
) -> None:
    """A full refresh replaces the table on purpose, so inputs emptied since the last build empty it."""
    project_dir: Path = tmp_path / "full_refresh_cursor_floor"
    shutil.copytree(_CURSOR_FLOOR_FIXTURE, project_dir)
    first: object = run_sqb(command=("--no-color", "build"), project_dir=project_dir)
    assert first.returncode == 0, first.stdout + first.stderr
    seed: Path = project_dir / "sql/seeds/order_events.csv"
    _ = seed.write_text(seed.read_text().splitlines()[0] + "\n")

    refresh: object = run_sqb(
        command=("--no-color", "build", "--full-refresh"), project_dir=project_dir
    )

    output: str = refresh.stdout + refresh.stderr
    assert refresh.returncode == 0, output
    counts: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "shop.duckdb",
        sql="SELECT (SELECT COUNT(*) FROM main.appended_events), "
        "(SELECT COUNT(*) FROM main.merged_events), (SELECT COUNT(*) FROM main.replaced_events), "
        "(SELECT COUNT(*) FROM main.resumed_events)",
    )
    assert counts == [test_case.expected_counts], output


@pytest.mark.parametrize(
    "test_case",
    [
        RaisedCursorFloorE2ETestCase(
            description="new rows load in the same build",
            before_build=("--no-color", "plan"),
            build_args=(),
            expected_rows=(*_EVENTS_FROM_FLOOR, (5, 50, 500), (6, 60, 600)),
        ),
        RaisedCursorFloorE2ETestCase(
            description="new rows load in an earlier build",
            before_build=("--no-color", "build", "--select", "order_events"),
            build_args=("--select", "resumed_events"),
            expected_rows=(*_EVENTS_FROM_FLOOR, (5, 50, 500), (6, 60, 600)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_exclusive_append_when_its_cursor_start_rises_past_the_table_then_the_floor_row_loads(
    test_case: RaisedCursorFloorE2ETestCase, tmp_path: Path
) -> None:
    """The floor is inclusive even where an exclusive append would resume after the table's last row."""
    project_dir: Path = tmp_path / "full_refresh_cursor_floor"
    shutil.copytree(_CURSOR_FLOOR_FIXTURE, project_dir)
    first: object = run_sqb(command=("--no-color", "build"), project_dir=project_dir)
    assert first.returncode == 0, first.stdout + first.stderr
    model: Path = project_dir / "sql/models/resumed_events.sql"
    _ = model.write_text(model.read_text().replace("cursor_start 25,", "cursor_start 50,"))
    seed: Path = project_dir / "sql/seeds/order_events.csv"
    _ = seed.write_text(seed.read_text() + "5,50,500\n6,60,600\n")
    before: object = run_sqb(command=test_case.before_build, project_dir=project_dir)
    assert before.returncode == 0, before.stdout + before.stderr

    raised: object = run_sqb(
        command=("--no-color", "build", *test_case.build_args), project_dir=project_dir
    )

    output: str = raised.stdout + raised.stderr
    assert raised.returncode == 0, output
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "shop.duckdb",
        sql="SELECT order_id, event_id, amount FROM main.resumed_events ORDER BY order_id",
    )
    assert tuple(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        FullRefreshFloorPlanE2ETestCase(
            description="an append plans from its floor to its input's last event",
            model="appended_events",
            expected_bounds={"start": "25", "end": "41"},
            expected_batch_count=None,
        ),
        FullRefreshFloorPlanE2ETestCase(
            description="a microbatch plans one batch per day from its floor",
            model="batched_events",
            expected_bounds={"start": "2024-01-02T00:00:00", "end": "2024-01-05T00:00:00"},
            expected_batch_count=3,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cursor_start_floor_when_planning_a_full_refresh_then_the_window_starts_at_the_floor(
    test_case: FullRefreshFloorPlanE2ETestCase, tmp_path: Path
) -> None:
    """The plan shows the window the refresh loads, not the table's last value or no window."""
    project_dir: Path = tmp_path / "full_refresh_cursor_floor"
    shutil.copytree(_CURSOR_FLOOR_FIXTURE, project_dir)
    first: object = run_sqb(command=("--no-color", "build"), project_dir=project_dir)
    assert first.returncode == 0, first.stdout + first.stderr

    plan: object = run_sqb(
        command=("plan", "--full-refresh", "--select", test_case.model, "--json"),
        project_dir=project_dir,
    )

    assert plan.returncode == 0, plan.stdout + plan.stderr
    cursor: dict[str, object] = json.loads(plan.stdout)["models"][0]["cursor"]
    assert (cursor["resolved_bounds"], cursor["planned_batch_count"]) == (
        test_case.expected_bounds,
        test_case.expected_batch_count,
    ), plan.stdout


@pytest.mark.parametrize(
    "test_case",
    [
        FormatChangeRefreshE2ETestCase(
            description="dashed days become compact days",
            new_format="%Y%m%d",
            expected_rows=(("20240103", 30), ("20240104", 40)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_cursor_start_floor_when_the_cursor_format_changes_then_a_full_refresh_rebuilds(
    test_case: FormatChangeRefreshE2ETestCase, tmp_path: Path
) -> None:
    """A full refresh replaces the table, so it never reads cursor values in the old format."""
    project_dir: Path = tmp_path / "full_refresh_cursor_floor"
    shutil.copytree(_CURSOR_FLOOR_FIXTURE, project_dir)
    first: object = run_sqb(command=("--no-color", "build"), project_dir=project_dir)
    assert first.returncode == 0, first.stdout + first.stderr
    model: Path = project_dir / "sql/models/formatted_events.sql"
    _ = model.write_text(model.read_text().replace("'%Y-%m-%d'", f"'{test_case.new_format}'"))
    seed: Path = project_dir / "sql/seeds/daily_events.csv"
    header, *events = seed.read_text().splitlines()
    _ = seed.write_text(
        "\n".join((header, *(event.replace("-", "", 2) for event in events))) + "\n"
    )
    reseeded: object = run_sqb(
        command=("--no-color", "build", "--select", "daily_events"), project_dir=project_dir
    )
    assert reseeded.returncode == 0, reseeded.stdout + reseeded.stderr

    refresh: object = run_sqb(
        command=("--no-color", "build", "--full-refresh", "--select", "formatted_events"),
        project_dir=project_dir,
    )

    output: str = refresh.stdout + refresh.stderr
    assert refresh.returncode == 0, output
    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=project_dir / "shop.duckdb",
        sql="SELECT event_day, amount FROM main.formatted_events ORDER BY event_day",
    )
    assert tuple(rows) == test_case.expected_rows, output


@pytest.mark.parametrize(
    "test_case",
    [
        TimestampCursorBuildOverrideE2ETestCase(
            description="build honors timestamp cursor start override",
            repo_files={
                "sqlbuild_project.toml": dedent(
                    """
                    name = "timestamp_cursor_override_project"
                    adapter = "duckdb"

                    [connection]
                    database = "timestamp_cursor_override.duckdb"

                    [defaults]
                    materialized = "table"
                    """
                ).strip()
                + "\n",
                "sql/sources/raw.yml": dedent(
                    """
                    sources:
                      - name: raw_orders
                        description: Test source raw_orders.
                        schema: main
                        table: raw_orders
                    """
                ).strip()
                + "\n",
                "sql/models/orders.sql": dedent(
                    """
                    MODEL (description "Test model orders.",
                      materialized incremental,
                      incremental_strategy append,
                      cursor ordered_at,
                      cursor_type timestamp,
                      cursor_grain second,
                    );

                    SELECT id, ordered_at
                    FROM __source("raw_orders")
                    """
                ).strip()
                + "\n",
            },
            initial_seed_sql=dedent(
                """
                CREATE TABLE main.raw_orders (id INTEGER, ordered_at TIMESTAMP);

                INSERT INTO main.raw_orders VALUES
                  (1, '2026-01-01 00:00:00'),
                  (2, '2026-01-01 01:00:00'),
                  (3, '2026-01-01 02:00:00');
                """
            ).strip(),
            command=(
                "--no-color",
                "build",
                "--start-cursor-ts",
                "2026-01-01T01:00:00",
                "--end-cursor-ts",
                "2026-01-01T03:00:00",
            ),
            expected_exit_code=0,
            expected_runtime_sql_fragment=(
                "WHERE ordered_at >= TIMESTAMP '2026-01-01T01:00:00' "
                "AND ordered_at < TIMESTAMP '2026-01-01T03:00:00'"
            ),
            expected_query_results=(
                (
                    ("SELECT id, CAST(ordered_at AS VARCHAR) FROM main.orders ORDER BY id"),
                    (
                        (2, "2026-01-01 01:00:00"),
                        (3, "2026-01-01 02:00:00"),
                    ),
                ),
            ),
        ),
        TimestampCursorBuildOverrideE2ETestCase(
            description="build types untyped cursor flags from the selected timestamp model",
            repo_files={
                "sqlbuild_project.toml": dedent(
                    """
                    name = "timestamp_cursor_override_project"
                    adapter = "duckdb"

                    [connection]
                    database = "timestamp_cursor_override.duckdb"

                    [defaults]
                    materialized = "table"
                    """
                ).strip()
                + "\n",
                "sql/sources/raw.yml": dedent(
                    """
                    sources:
                      - name: raw_orders
                        description: Test source raw_orders.
                        schema: main
                        table: raw_orders
                    """
                ).strip()
                + "\n",
                "sql/models/orders.sql": dedent(
                    """
                    MODEL (description "Test model orders.",
                      materialized incremental,
                      incremental_strategy append,
                      cursor ordered_at,
                      cursor_type timestamp,
                      cursor_grain second,
                    );

                    SELECT id, ordered_at
                    FROM __source("raw_orders")
                    """
                ).strip()
                + "\n",
            },
            initial_seed_sql=dedent(
                """
                CREATE TABLE main.raw_orders (id INTEGER, ordered_at TIMESTAMP);

                INSERT INTO main.raw_orders VALUES
                  (1, '2026-01-01 00:00:00'),
                  (2, '2026-01-01 01:00:00'),
                  (3, '2026-01-01 02:00:00');
                """
            ).strip(),
            command=(
                "--no-color",
                "build",
                "--start-cursor",
                "2026-01-01T01:00:00",
                "--end-cursor",
                "2026-01-01T03:00:00",
            ),
            expected_exit_code=0,
            expected_runtime_sql_fragment=(
                "WHERE ordered_at >= TIMESTAMP '2026-01-01T01:00:00' "
                "AND ordered_at < TIMESTAMP '2026-01-01T03:00:00'"
            ),
            expected_query_results=(
                (
                    ("SELECT id, CAST(ordered_at AS VARCHAR) FROM main.orders ORDER BY id"),
                    (
                        (2, "2026-01-01 01:00:00"),
                        (3, "2026-01-01 02:00:00"),
                    ),
                ),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_timestamp_cursor_start_override_when_building_then_lower_bound_is_applied(
    test_case: TimestampCursorBuildOverrideE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="timestamp_cursor_override_project",
        repo_files=test_case.repo_files,
    )
    db_path: Path = project_dir / "timestamp_cursor_override.duckdb"

    import duckdb

    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(db_path))
    connection.execute(test_case.initial_seed_sql)
    connection.close()

    result: object = run_sqb(command=test_case.command, project_dir=project_dir)
    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr

    runtime_sql: str = (project_dir / "target" / "run" / "sql" / "models" / "orders.sql").read_text(
        encoding="utf-8"
    )
    assert test_case.expected_runtime_sql_fragment in runtime_sql

    query: str
    expected_rows: tuple[tuple[object, ...], ...]
    for query, expected_rows in test_case.expected_query_results:
        actual_rows: list[tuple[object, ...]] = query_duckdb(db_path=db_path, sql=query)
        assert tuple(tuple(row) for row in actual_rows) == expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        UntypedCursorOverrideSelectionE2ETestCase(
            description="selection mixing cursor types is rejected",
            command=("--no-color", "plan", "--start-cursor", "1"),
            expected_exit_code=1,
            expected_output_fragments=(
                "S303",
                "--start-cursor and --end-cursor need one cursor type, but the selection mixes "
                "integer cursor models (order_ids) and timestamp cursor models (orders)",
            ),
        ),
        UntypedCursorOverrideSelectionE2ETestCase(
            description="positional selection of one cursor type types the flags",
            command=("--no-color", "plan", "--select", "+order_ids", "--start-cursor", "1"),
            expected_exit_code=0,
            expected_output_fragments=("order_ids",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_untyped_cursor_flags_when_planning_selection_then_types_must_agree(
    test_case: UntypedCursorOverrideSelectionE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="mixed_cursor_project",
        repo_files=_MIXED_CURSOR_PROJECT_FILES,
    )

    result: object = run_sqb(command=test_case.command, project_dir=project_dir)

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    fragment: str
    for fragment in test_case.expected_output_fragments:
        assert fragment in result.stdout + result.stderr
