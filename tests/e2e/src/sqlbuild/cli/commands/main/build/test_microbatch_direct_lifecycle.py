"""E2E coverage for direct microbatch state lifecycle invariants."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    ConcurrentMicrobatchBehaviorE2ETestCase,
    MicrobatchCommentsE2ETestCase,
    MicrobatchDeclaredTypeE2ETestCase,
    MicrobatchRebuildGenerationE2ETestCase,
    StatelessSerialMicrobatchE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    direct_microbatch_project_toml,
    duckdb_relation_comments,
    raw_events_source_yml,
    rebuild_generation_model_sql,
    recorded_microbatch_generation,
    rewind_orders_to_marker_release,
    timestamp_microbatch_model_sql,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

# Hours the first build completes and the rebuild leaves alone; a rebuild that lost the
# ledger recomputes them, recording a second completion each.
_ONCE_EACH_EARLY_PARTITION: list[tuple[str, int]] = [
    ("2026-01-01T00:00:00", 1),
    ("2026-01-01T01:00:00", 1),
]
_ORDERS_COMMENTS: dict[str, object] = {"orders": "Test model.", "orders.id": "Order id."}
# The window the previous history lacks, as a partial restore or an interrupted run leaves it.
_HOLE_START: str = "2026-01-01T01:00:00"
_LOSE_HOLE_SQL: str = (
    f"DELETE FROM main._sqlbuild_microbatches WHERE partition_start = '{_HOLE_START}'; "
    "DELETE FROM main.orders WHERE id = 2"
)
_NO_SQL: str = "SELECT 1"
# A NULL id fails the rebuild's `not_null` audit before promotion.
_NULL_ID_SQL: str = "INSERT INTO raw_events VALUES (NULL, '2026-01-01 03:45:00', 'x')"
_CLEAR_NULL_ID_SQL: str = "DELETE FROM raw_events WHERE id IS NULL"
# Promotion committed, but the copy of its history to the adopted generation never landed.
_LOSE_PUBLISH_SQL: str = (
    "DELETE FROM main._sqlbuild_microbatches "
    "WHERE physical_generation_id <> '{previous}' AND physical_generation_id NOT LIKE 'rebuild:%'"
)
_REPLAYED_VALUE: str = "payload || '!'"


@pytest.mark.parametrize(
    "test_case",
    [
        StatelessSerialMicrobatchE2ETestCase(
            description="concurrency capability disabled remains stateless",
            settings_toml="",
            expected_complexity_warning_count=0,
            expected_state_table_count=0,
        ),
        StatelessSerialMicrobatchE2ETestCase(
            description="capability enabled with model ceiling one remains stateless",
            settings_toml=("\n[settings]\nconcurrency = 3\nmicrobatch_concurrency = true\n"),
            expected_complexity_warning_count=0,
            expected_state_table_count=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_serial_microbatch_when_building_then_state_table_is_not_used(
    test_case: StatelessSerialMicrobatchE2ETestCase, tmp_path: Path
) -> None:
    project_name: str = "serial_microbatch_ledger"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=project_name,
        repo_files={
            "sqlbuild_project.toml": direct_microbatch_project_toml(
                project_name=project_name,
                database_name="serial.duckdb",
                settings_toml=test_case.settings_toml,
            ),
            "sql/sources/raw.yml": raw_events_source_yml(),
            "sql/models/orders.sql": timestamp_microbatch_model_sql(
                value_expression="payload",
                batch_concurrency=1,
                replay_policy="forward",
            ),
        },
    )
    db_path: Path = project_dir / "serial.duckdb"
    execute_duckdb(
        db_path=db_path,
        sql=(
            "CREATE TABLE raw_events (id INTEGER, event_time TIMESTAMP, payload VARCHAR); "
            "INSERT INTO raw_events VALUES "
            "(1, '2026-01-01 00:15:00', 'a'), "
            "(2, '2026-01-01 02:15:00', 'b')"
        ),
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    output: str = result.stdout + result.stderr

    assert result.returncode == 0, output
    assert (
        output.count("Concurrent microbatch execution is enabled")
        == test_case.expected_complexity_warning_count
    )
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT id, value FROM main.orders ORDER BY id",
    ) == [(1, "a"), (2, "b")]
    maximum_timestamps: tuple[object, ...] = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT (SELECT MAX(event_time) FROM main.orders), "
            "(SELECT MAX(event_time) FROM main.raw_events)"
        ),
    )[0]
    assert maximum_timestamps[0] == maximum_timestamps[1]
    state_table_count: int = int(
        query_duckdb(
            db_path=db_path,
            sql=(
                "SELECT COUNT(*) FROM information_schema.tables "
                "WHERE table_schema = 'main' AND table_name = '_sqlbuild_microbatches'"
            ),
        )[0][0]
    )
    assert state_table_count == test_case.expected_state_table_count


@pytest.mark.parametrize(
    "test_case",
    [
        MicrobatchDeclaredTypeE2ETestCase(
            description="default policy", on_schema_change="append_new_columns"
        ),
        MicrobatchDeclaredTypeE2ETestCase(description="fail policy", on_schema_change="fail"),
        MicrobatchDeclaredTypeE2ETestCase(
            description="sync policy keeps the declared type", on_schema_change="sync_all_columns"
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_declared_type_unlike_source_when_building_microbatch_twice_then_second_build_appends(
    test_case: MicrobatchDeclaredTypeE2ETestCase, tmp_path: Path
) -> None:
    project_name: str = "declared_type_microbatch"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=project_name,
        repo_files={
            "sqlbuild_project.toml": direct_microbatch_project_toml(
                project_name=project_name, database_name="typed.duckdb", settings_toml=""
            ),
            "sql/sources/raw.yml": raw_events_source_yml(),
            "sql/models/orders.sql": timestamp_microbatch_model_sql(
                value_expression="payload",
                batch_concurrency=1,
                replay_policy="forward",
                extra_config=(
                    f"on_schema_change {test_case.on_schema_change},\n"
                    "columns (id (type BIGINT), event_time (type TIMESTAMP), "
                    "value (type VARCHAR)),"
                ),
            ),
        },
    )
    db_path: Path = project_dir / "typed.duckdb"
    execute_duckdb(
        db_path=db_path,
        sql=(
            "CREATE TABLE raw_events (id INTEGER, event_time TIMESTAMP, payload VARCHAR); "
            "INSERT INTO raw_events VALUES (1, '2026-01-01 00:15:00', 'a')"
        ),
    )
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    execute_duckdb(
        db_path=db_path, sql="INSERT INTO raw_events VALUES (2, '2026-01-01 02:15:00', 'b')"
    )

    second: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert second.returncode == 0, second.stdout + second.stderr
    assert (
        tuple(query_duckdb(db_path=db_path, sql="SELECT id, value FROM main.orders ORDER BY id"))
        == test_case.expected_rows
    )
    assert query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT data_type FROM information_schema.columns "
            "WHERE table_name = 'orders' AND column_name = 'id'"
        ),
    ) == [(test_case.expected_id_type,)]


@pytest.mark.parametrize(
    "test_case",
    [
        ConcurrentMicrobatchBehaviorE2ETestCase(
            description="integer microbatch includes the current maximum in concurrent work"
        )
    ],
    ids=lambda case: case.description,
)
def test_given_integer_cursor_maximum_when_building_then_half_open_batches_include_final_value(
    test_case: ConcurrentMicrobatchBehaviorE2ETestCase, tmp_path: Path
) -> None:
    project_name: str = "integer_microbatch_maximum"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=project_name,
        repo_files={
            "sqlbuild_project.toml": direct_microbatch_project_toml(
                project_name=project_name,
                database_name="integer_maximum.duckdb",
                settings_toml=("\n[settings]\nconcurrency = 3\nmicrobatch_concurrency = true\n"),
            ),
            "sql/sources/raw.yml": raw_events_source_yml(),
            "sql/models/orders.sql": (
                "MODEL (description 'Test model orders.',\n"
                "  materialized incremental,\n"
                "  incremental_strategy delete_insert,\n"
                "  incremental_mode microbatch,\n"
                "  microbatch_strategy watermark,\n"
                "  cursor_watermark_mode all,\n"
                "  cursor id,\n"
                "  cursor_type integer,\n"
                "  cursor_inputs (raw_events (column id, roles [filter, watermark]),),\n"
                '  batch_size "2",\n'
                "  batch_concurrency 3,\n"
                ");\n\n"
                "SELECT id, payload AS value\n"
                'FROM __source("raw_events")\n'
                "WHERE id >= __cursor_start() AND id < __cursor_end()\n"
            ),
        },
    )
    db_path: Path = project_dir / "integer_maximum.duckdb"
    execute_duckdb(
        db_path=db_path,
        sql=(
            "CREATE TABLE raw_events (id INTEGER, payload VARCHAR); "
            "INSERT INTO raw_events VALUES (0, 'a'), (1, 'b'), (2, 'c')"
        ),
    )
    initial: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    execute_duckdb(
        db_path=db_path,
        sql="INSERT INTO raw_events VALUES (3, 'd'), (4, 'e')",
    )

    incremental: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert initial.returncode == test_case.expected_exit_code, initial.stdout + initial.stderr
    assert incremental.returncode == test_case.expected_exit_code, (
        incremental.stdout + incremental.stderr
    )
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT id, value FROM main.orders ORDER BY id",
    ) == [(0, "a"), (1, "b"), (2, "c"), (3, "d"), (4, "e")]
    assert (
        query_duckdb(
            db_path=db_path,
            sql=(
                "SELECT MAX(CAST(partition_end AS BIGINT)) "
                "FROM main._sqlbuild_microbatches "
                "WHERE record_type = 'partition_completion' AND cursor_type = 'integer'"
            ),
        )[0][0]
        > 4
    )


@pytest.mark.parametrize(
    "test_case",
    [
        ConcurrentMicrobatchBehaviorE2ETestCase(
            description="first run and full refresh serialize target bootstrap"
        )
    ],
    ids=lambda case: case.description,
)
def test_given_concurrent_ceiling_when_first_run_and_full_refresh_then_target_bootstrap_is_safe(
    test_case: ConcurrentMicrobatchBehaviorE2ETestCase, tmp_path: Path
) -> None:
    project_name: str = "microbatch_bootstrap_safety"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=project_name,
        repo_files={
            "sqlbuild_project.toml": direct_microbatch_project_toml(
                project_name=project_name,
                database_name="bootstrap.duckdb",
                settings_toml=("\n[settings]\nconcurrency = 3\nmicrobatch_concurrency = true\n"),
            ),
            "sql/sources/raw.yml": raw_events_source_yml(),
            "sql/models/orders.sql": timestamp_microbatch_model_sql(
                value_expression="payload",
                batch_concurrency=3,
                replay_policy="forward",
            ),
        },
    )
    db_path: Path = project_dir / "bootstrap.duckdb"
    execute_duckdb(
        db_path=db_path,
        sql=(
            "CREATE TABLE raw_events (id INTEGER, event_time TIMESTAMP, payload VARCHAR); "
            "INSERT INTO raw_events VALUES "
            "(1, '2026-01-01 00:30:00', 'a'), "
            "(2, '2026-01-01 01:30:00', 'b'), "
            "(3, '2026-01-01 02:30:00', 'c')"
        ),
    )

    initial: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    execute_duckdb(
        db_path=db_path,
        sql=(
            "INSERT INTO raw_events VALUES "
            "(4, '2026-01-01 03:30:00', 'd'), "
            "(5, '2026-01-01 04:30:00', 'e')"
        ),
    )
    refreshed: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--full-refresh"), project_dir=project_dir
    )

    assert initial.returncode == test_case.expected_exit_code, initial.stdout + initial.stderr
    assert refreshed.returncode == test_case.expected_exit_code, refreshed.stdout + refreshed.stderr
    assert "Concurrent microbatch execution is enabled" not in (
        initial.stdout + initial.stderr + refreshed.stdout + refreshed.stderr
    )
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT id, value FROM main.orders ORDER BY id",
    ) == [(1, "a"), (2, "b"), (3, "c"), (4, "d"), (5, "e")]
    assert query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT COUNT(*) FROM information_schema.tables "
            "WHERE table_schema = 'main' AND table_name LIKE 'orders__delta%'"
        ),
    ) == [(0,)]
    assert (
        query_duckdb(
            db_path=db_path,
            sql=(
                "SELECT COUNT(DISTINCT physical_generation_id) "
                "FROM main._sqlbuild_microbatches "
                "WHERE record_type = 'partition_completion'"
            ),
        )[0][0]
        >= 2
    )


@pytest.mark.parametrize(
    "test_case",
    [
        ConcurrentMicrobatchBehaviorE2ETestCase(
            description="out of band target recreation rebuilds the target rows"
        )
    ],
    ids=lambda case: case.description,
)
def test_given_recreated_target_when_building_then_its_rows_are_rebuilt(
    test_case: ConcurrentMicrobatchBehaviorE2ETestCase, tmp_path: Path
) -> None:
    project_name: str = "microbatch_recreated_target"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=project_name,
        repo_files={
            "sqlbuild_project.toml": direct_microbatch_project_toml(
                project_name=project_name,
                database_name="recreated.duckdb",
                settings_toml="\n[settings]\nmicrobatch_concurrency = true\n",
            ),
            "sql/sources/raw.yml": raw_events_source_yml(),
            "sql/models/orders.sql": timestamp_microbatch_model_sql(
                value_expression="payload",
                batch_concurrency=2,
                replay_policy="forward",
            ),
        },
    )
    db_path: Path = project_dir / "recreated.duckdb"
    execute_duckdb(
        db_path=db_path,
        sql=(
            "CREATE TABLE raw_events (id INTEGER, event_time TIMESTAMP, payload VARCHAR); "
            "INSERT INTO raw_events VALUES "
            "(1, '2026-01-01 00:30:00', 'a'), "
            "(2, '2026-01-01 01:30:00', 'b')"
        ),
    )
    initial: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    execute_duckdb(
        db_path=db_path,
        sql=(
            "DROP TABLE main.orders; "
            "CREATE TABLE main.orders (id INTEGER, event_time TIMESTAMP, value VARCHAR)"
        ),
    )
    rebuilt: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert initial.returncode == test_case.expected_exit_code, initial.stdout + initial.stderr
    assert rebuilt.returncode == test_case.expected_exit_code, rebuilt.stdout + rebuilt.stderr
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT id, value FROM main.orders ORDER BY id",
    ) == [(1, "a"), (2, "b")]


@pytest.mark.parametrize(
    "test_case",
    [
        MicrobatchCommentsE2ETestCase(
            description="described model keeps its comments and history across builds",
            before_rebuild=recorded_microbatch_generation,
            expected_partition_counts=_ONCE_EACH_EARLY_PARTITION,
            expected_comments=_ORDERS_COMMENTS,
        ),
        MicrobatchCommentsE2ETestCase(
            description="marker comment history resumes and the description replaces the marker",
            before_rebuild=rewind_orders_to_marker_release,
            expected_partition_counts=_ONCE_EACH_EARLY_PARTITION,
            expected_comments=_ORDERS_COMMENTS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_described_concurrent_microbatch_when_rebuilding_then_no_batch_is_recomputed(
    test_case: MicrobatchCommentsE2ETestCase, tmp_path: Path
) -> None:
    project_name: str = "microbatch_comments"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=project_name,
        repo_files={
            "sqlbuild_project.toml": direct_microbatch_project_toml(
                project_name=project_name,
                database_name="warehouse.duckdb",
                settings_toml=(
                    "\n[settings]\nmicrobatch_concurrency = true\n"
                    'microbatch_unaccounted_partition_policy = "recover_all"\n'
                ),
            ),
            "sql/sources/raw.yml": raw_events_source_yml(),
            "sql/models/orders.sql": timestamp_microbatch_model_sql(
                value_expression="payload",
                batch_concurrency=2,
                replay_policy="forward",
                extra_config=(
                    'columns (id (type INTEGER, description "Order id."), '
                    "event_time (type TIMESTAMP), value (type VARCHAR)),"
                ),
            ),
        },
    )
    db_path: Path = project_dir / "warehouse.duckdb"
    execute_duckdb(
        db_path=db_path,
        sql=(
            "CREATE TABLE raw_events (id INTEGER, event_time TIMESTAMP, payload VARCHAR); "
            "INSERT INTO raw_events VALUES "
            "(1, '2026-01-01 00:30:00', 'a'), "
            "(2, '2026-01-01 01:30:00', 'b'), "
            "(3, '2026-01-01 02:30:00', 'c'), "
            "(4, '2026-01-01 03:30:00', 'd')"
        ),
    )
    initial: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert initial.returncode == 0, initial.stdout + initial.stderr
    generation: str = test_case.before_rebuild(db_path)

    rebuilt: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert rebuilt.returncode == 0, rebuilt.stdout + rebuilt.stderr
    assert (
        query_duckdb(
            db_path=db_path,
            sql=(
                "SELECT partition_start, COUNT(*) FROM main._sqlbuild_microbatches "
                "WHERE partition_start IN ('2026-01-01T00:00:00', '2026-01-01T01:00:00') "
                "AND physical_generation_id NOT LIKE 'rebuild:%' "
                "GROUP BY partition_start ORDER BY partition_start"
            ),
        )
        == test_case.expected_partition_counts
    )
    assert recorded_microbatch_generation(db_path) == generation
    assert duckdb_relation_comments(project_dir) == test_case.expected_comments


@pytest.mark.parametrize(
    "test_case",
    [
        MicrobatchRebuildGenerationE2ETestCase(
            description="failed full refresh leaves the previous history adopted",
            attempt_flags=("--full-refresh",),
            attempt_value_expression="payload",
            before_attempt_sql=_NULL_ID_SQL,
            after_attempt_sql=_CLEAR_NULL_ID_SQL,
            following_value_expression="payload",
            expected_outcome=(False, True, False, True, True),
        ),
        MicrobatchRebuildGenerationE2ETestCase(
            description="promoted full refresh is adopted",
            attempt_flags=("--full-refresh",),
            attempt_value_expression="payload",
            before_attempt_sql=_NO_SQL,
            after_attempt_sql=_NO_SQL,
            following_value_expression="payload",
            expected_outcome=(True, False, False, False, True),
        ),
        MicrobatchRebuildGenerationE2ETestCase(
            description="full refresh that loses its publish leaves the previous history adopted",
            attempt_flags=("--full-refresh",),
            attempt_value_expression="payload",
            before_attempt_sql=_NO_SQL,
            after_attempt_sql=_LOSE_PUBLISH_SQL,
            following_value_expression="payload",
            expected_outcome=(True, True, False, True, True),
        ),
        MicrobatchRebuildGenerationE2ETestCase(
            description="failed full replay leaves the previous history adopted",
            attempt_flags=(),
            attempt_value_expression=_REPLAYED_VALUE,
            before_attempt_sql=_NULL_ID_SQL,
            after_attempt_sql=_CLEAR_NULL_ID_SQL,
            following_value_expression="payload",
            expected_outcome=(False, True, False, True, True),
        ),
        MicrobatchRebuildGenerationE2ETestCase(
            description="promoted full replay is adopted",
            attempt_flags=(),
            attempt_value_expression=_REPLAYED_VALUE,
            before_attempt_sql=_NO_SQL,
            after_attempt_sql=_NO_SQL,
            following_value_expression=_REPLAYED_VALUE,
            expected_outcome=(True, False, False, False, True),
        ),
        MicrobatchRebuildGenerationE2ETestCase(
            description="full replay that loses its publish leaves the previous history adopted",
            attempt_flags=(),
            attempt_value_expression=_REPLAYED_VALUE,
            before_attempt_sql=_NO_SQL,
            after_attempt_sql=_LOSE_PUBLISH_SQL,
            following_value_expression=_REPLAYED_VALUE,
            expected_outcome=(True, True, False, True, True),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_history_gap_when_a_rebuild_fails_or_is_promoted_then_the_next_build_adopts_only_live_history(
    test_case: MicrobatchRebuildGenerationE2ETestCase, tmp_path: Path
) -> None:
    project_name: str = "microbatch_rebuild_generation"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=project_name,
        repo_files={
            "sqlbuild_project.toml": direct_microbatch_project_toml(
                project_name=project_name,
                database_name="warehouse.duckdb",
                settings_toml=(
                    "\n[settings]\nmicrobatch_concurrency = true\n"
                    'microbatch_unaccounted_partition_policy = "recover_all"\n'
                ),
            ),
            "sql/sources/raw.yml": raw_events_source_yml(),
            "sql/models/orders.sql": rebuild_generation_model_sql(value_expression="payload"),
        },
    )
    model_path: Path = project_dir / "sql" / "models" / "orders.sql"
    db_path: Path = project_dir / "warehouse.duckdb"
    execute_duckdb(
        db_path=db_path,
        sql=(
            "CREATE TABLE raw_events (id INTEGER, event_time TIMESTAMP, payload VARCHAR); "
            "INSERT INTO raw_events VALUES "
            "(1, '2026-01-01 00:30:00', 'a'), "
            "(2, '2026-01-01 01:30:00', 'b'), "
            "(3, '2026-01-01 02:30:00', 'c'), "
            "(4, '2026-01-01 03:30:00', 'd')"
        ),
    )
    initial: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert initial.returncode == 0, initial.stdout + initial.stderr
    previous: str = recorded_microbatch_generation(db_path)
    execute_duckdb(db_path=db_path, sql=_LOSE_HOLE_SQL)
    execute_duckdb(db_path=db_path, sql=test_case.before_attempt_sql)
    model_path.write_text(
        rebuild_generation_model_sql(value_expression=test_case.attempt_value_expression),
        encoding="utf-8",
    )
    attempt: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", *test_case.attempt_flags), project_dir=project_dir
    )
    execute_duckdb(db_path=db_path, sql=test_case.after_attempt_sql.format(previous=previous))
    model_path.write_text(
        rebuild_generation_model_sql(value_expression=test_case.following_value_expression),
        encoding="utf-8",
    )
    execute_duckdb(
        db_path=db_path,
        sql="INSERT INTO raw_events VALUES (5, '2026-01-01 04:30:00', 'e')",
    )
    following: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert following.returncode == 0, following.stdout + following.stderr

    last_run, written = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT execution_run_id, physical_generation_id FROM main._sqlbuild_microbatches "
            "WHERE record_type = 'partition_completion' "
            "ORDER BY created_at DESC, event_id DESC LIMIT 1"
        ),
    )[0]
    recomputed: bool = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT COUNT(*) > 0 FROM main._sqlbuild_microbatches "
            "WHERE record_type = 'partition_completion' "
            f"AND partition_start = '{_HOLE_START}' AND execution_run_id = '{last_run}'"
        ),
    )[0][0]
    hole_row: bool = query_duckdb(
        db_path=db_path, sql="SELECT COUNT(*) > 0 FROM main.orders WHERE id = 2"
    )[0][0]
    published_when_promoted: bool = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT COUNT(*) = 0 FROM main._sqlbuild_microbatches AS live "
            "JOIN main._sqlbuild_microbatches AS pending "
            "ON pending.execution_run_id = live.execution_run_id "
            "WHERE pending.physical_generation_id LIKE 'rebuild:%' "
            "AND live.physical_generation_id NOT LIKE 'rebuild:%' "
            "AND live.created_at <= pending.created_at"
        ),
    )[0][0]
    assert published_when_promoted, "a published row is dated before its run's pending history"
    assert (
        attempt.returncode == 0,
        written == previous,
        str(written).startswith("rebuild:"),
        recomputed,
        hole_row,
    ) == test_case.expected_outcome, attempt.stdout + attempt.stderr


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
