"""Loads write through ClickHouse with SQLLoad's settings; a load connection setting one otherwise is refused."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseLoadSettingClashE2ETestCase,
    ClickHouseLoadSettingsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    build_load_settings_project_files,
    build_unique_schema_name,
    cleanup_clickhouse_schema,
    execute_clickhouse_sql,
    fetch_clickhouse_rows,
    profiled_user,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_CLASH_FRAGMENTS: tuple[str, ...] = (
    "A723",
    "[connections.loader] settings set async_insert = 1, but SQLLoad loads with async_insert = 0",
    "use a separate connection for loads",
)
_LOCKED_FRAGMENTS: tuple[str, ...] = (
    "A724",
    "change async_insert (locked at 1; needs 0)",
    "connect as a user who may",
)
_CLASH: tuple[str, str] = ("max_threads = 4", "settings = { async_insert = 1 }")
_LOCKED: tuple[str, str] = ("async_insert = 1 CONST", "")
_NEUTRAL_PROFILE: str = "max_threads = 4"


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseLoadSettingClashE2ETestCase(
            description="sqb build refuses a clashing setting before anything builds or loads",
            command=("--no-color", "build"),
            loader_profile=_CLASH[0],
            loader_settings=_CLASH[1],
            expected_fragments=_CLASH_FRAGMENTS,
        ),
        ClickHouseLoadSettingClashE2ETestCase(
            description="sqb plan refuses a clashing setting too",
            command=("--no-color", "plan"),
            loader_profile=_CLASH[0],
            loader_settings=_CLASH[1],
            expected_fragments=_CLASH_FRAGMENTS,
        ),
        ClickHouseLoadSettingClashE2ETestCase(
            description="sqb build refuses a server that locks a setting loads need",
            command=("--no-color", "build"),
            loader_profile=_LOCKED[0],
            loader_settings=_LOCKED[1],
            expected_fragments=_LOCKED_FRAGMENTS,
        ),
        ClickHouseLoadSettingClashE2ETestCase(
            description="sqb plan refuses it with the same error, not a traceback",
            command=("--no-color", "plan"),
            loader_profile=_LOCKED[0],
            loader_settings=_LOCKED[1],
            expected_fragments=(*_LOCKED_FRAGMENTS, "error[A724]"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_load_connection_that_cant_run_sqlloads_settings_when_running_then_it_is_refused(
    tmp_path: Path,
    test_case: ClickHouseLoadSettingClashE2ETestCase,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="sqb_load_settings")
    with profiled_user(config=clickhouse_e2e_config, profile=test_case.loader_profile) as loader:
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="load_settings",
            repo_files=build_load_settings_project_files(
                schema_name=schema,
                config=clickhouse_e2e_config,
                loader=loader,
                settings=("", test_case.loader_settings),
                landing=tmp_path / "load_settings" / "landing",
            ),
        )
        try:
            result: subprocess.CompletedProcess[str] = run_sqb(
                command=test_case.command, project_dir=project_dir
            )
            output: str = result.stdout + result.stderr
            databases: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
                config=clickhouse_e2e_config,
                sql=f"SELECT name FROM system.databases WHERE startsWith(name, '{schema}')",
            )

            assert result.returncode != 0, output
            assert all(fragment in output for fragment in test_case.expected_fragments), output
            assert "Traceback" not in output, output
            assert databases == (), output
        finally:
            cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
            cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=f"{schema}_raw")


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseLoadSettingsE2ETestCase(
            description="loads override the loader's server profile; models keep their own setting",
            loader_profile="session_timezone = 'Europe/Berlin', async_insert = 1",
            builder_profile=_NEUTRAL_PROFILE,
            builder_settings="settings = { async_insert = 1 }",
            expected_load_settings=(("0", "UTC", "0", "0"),),
            expected_model_settings=((1,),),
        ),
        ClickHouseLoadSettingsE2ETestCase(
            description="models insert synchronously unless their connection says otherwise",
            loader_profile="session_timezone = 'Europe/Berlin', async_insert = 1",
            builder_profile=_NEUTRAL_PROFILE,
            builder_settings="",
            expected_load_settings=(("0", "UTC", "0", "0"),),
            expected_model_settings=((0,),),
        ),
        ClickHouseLoadSettingsE2ETestCase(
            description="a model connection whose server profile locks async_insert still builds",
            loader_profile="session_timezone = 'Europe/Berlin', async_insert = 1",
            builder_profile=_LOCKED[0],
            builder_settings="",
            expected_load_settings=(("0", "UTC", "0", "0"),),
            expected_model_settings=((1,),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_load_and_model_connections_when_building_then_only_loads_run_with_sqlloads_settings(
    tmp_path: Path,
    test_case: ClickHouseLoadSettingsE2ETestCase,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="sqb_load_settings")
    with (
        profiled_user(config=clickhouse_e2e_config, profile=test_case.loader_profile) as loader,
        profiled_user(config=clickhouse_e2e_config, profile=test_case.builder_profile) as builder,
    ):
        project_dir: Path = prepare_inline_project(
            tmp_path=tmp_path,
            project_name="load_settings",
            repo_files=build_load_settings_project_files(
                schema_name=schema,
                config=builder,
                loader=loader,
                settings=(test_case.builder_settings, ""),
                landing=tmp_path / "load_settings" / "landing",
            ),
        )
        try:
            result: subprocess.CompletedProcess[str] = run_sqb(
                command=("--no-color", "build"), project_dir=project_dir
            )
            execute_clickhouse_sql(config=clickhouse_e2e_config, statements=("SYSTEM FLUSH LOGS",))
            load_settings: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
                config=clickhouse_e2e_config,
                sql=(
                    "SELECT DISTINCT Settings['async_insert'], Settings['session_timezone'], "
                    "Settings['input_format_null_as_default'], "
                    "Settings['max_partitions_per_insert_block'] "
                    "FROM system.query_log WHERE type = 'QueryFinish' AND query_kind = 'Insert' "
                    f"AND arrayExists(t -> startsWith(t, '{schema}_raw.') "
                    "AND position(t, '__sqlload_staging') > 0, tables)"
                ),
            )
            model_settings: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
                config=clickhouse_e2e_config,
                sql=f"SELECT async_insert FROM {schema}.order_count",
            )
            orders: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
                config=clickhouse_e2e_config, sql=f"SELECT orders FROM {schema}.order_count"
            )
            events: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
                config=clickhouse_e2e_config, sql=f"SELECT count() FROM {schema}_raw.raw_events"
            )

            assert result.returncode == 0, result.stdout + result.stderr
            assert load_settings == test_case.expected_load_settings
            assert model_settings == test_case.expected_model_settings
            assert orders == ((2,),)
            assert events == ((2,),)
        finally:
            cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
            cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=f"{schema}_raw")
