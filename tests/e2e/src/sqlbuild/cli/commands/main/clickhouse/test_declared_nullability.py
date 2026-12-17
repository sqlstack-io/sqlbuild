"""ClickHouse E2E coverage: a table stores its declared columns nullable unless nullable false."""

from __future__ import annotations

import subprocess
from dataclasses import asdict
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseKeyNullabilityE2ETestCase,
    ClickHouseMicrobatchNullabilityE2ETestCase,
    DeclaredNullabilityTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    build_clickhouse_project_toml,
    build_unique_schema_name,
    cleanup_clickhouse_schema,
    create_clickhouse_schema,
    execute_clickhouse_sql,
    fetch_clickhouse_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    DECLARED_NULLABILITY_CASES,
    prepare_inline_project,
    run_declared_nullability_builds,
    run_sqb,
)

_MICROBATCH_MODEL: str = (
    'MODEL (description "Hourly orders.",\n'
    "  materialized incremental,\n"
    "  incremental_strategy delete_insert,\n"
    "  incremental_mode microbatch,\n"
    "  microbatch_strategy watermark,\n"
    "  cursor_watermark_mode all,\n"
    "  cursor event_time,\n"
    "  cursor_type timestamp,\n"
    "  cursor_grain hour,\n"
    "  cursor_inputs (raw_orders (column event_time, roles [filter, watermark])),\n"
    "  batch_size 1h,\n"
    "  columns (id (type Int32), amount (type UInt64{amount})),\n"
    ");\n\n"
    'SELECT id, amount, event_time FROM __source("raw_orders")\n'
    "WHERE event_time >= __cursor_start() AND event_time < __cursor_end()\n"
)


@pytest.mark.parametrize(
    "test_case",
    [DeclaredNullabilityTestCase(**asdict(case)) for case in DECLARED_NULLABILITY_CASES],
    ids=lambda case: case.description,
)
def test_given_declared_columns_when_building_on_clickhouse_then_nullability_follows_them(
    test_case: DeclaredNullabilityTestCase,
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="declared_nullability")
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
    project_toml: str = build_clickhouse_project_toml(
        project_name="declared_nullability", schema_name=schema, config=clickhouse_e2e_config
    )
    try:
        result: subprocess.CompletedProcess[str] = run_declared_nullability_builds(
            materialized=test_case.materialized,
            contract=test_case.contract,
            builds=test_case.builds,
            project_toml=project_toml,
            types={"int": "Int32", "big": "UInt64", "text": "String"},
            tmp_path=tmp_path,
        )
        stored: tuple[tuple[str, bool], ...] = tuple(
            (str(row[0]), bool(row[1]))
            for row in fetch_clickhouse_rows(
                config=clickhouse_e2e_config,
                sql="SELECT name, startsWith(type, 'Nullable(') FROM system.columns "
                f"WHERE database = '{schema}' AND table = 'orders' ORDER BY name",
            )
        )

        output: str = result.stdout + result.stderr
        assert result.returncode == test_case.expected_exit_code, output
        assert all(fragment in output for fragment in test_case.expected_fragments), output
        assert stored == test_case.expected_nullable, output
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseMicrobatchNullabilityE2ETestCase(
            description="an existing nullable microbatch table keeps its nullability",
            first_amount="",
            expected_types=(("amount", "Nullable(UInt64)"), ("id", "Nullable(Int32)")),
        ),
        ClickHouseMicrobatchNullabilityE2ETestCase(
            description="a later microbatch window keeps a nullable false column non-nullable",
            first_amount=", nullable false",
            expected_types=(("amount", "UInt64"), ("id", "Nullable(Int32)")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_microbatch_target_when_amount_is_declared_nullable_false_then_windows_append(
    test_case: ClickHouseMicrobatchNullabilityE2ETestCase,
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="microbatch_nullability")
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
    execute_clickhouse_sql(
        config=clickhouse_e2e_config,
        statements=(
            f"CREATE TABLE {schema}.raw_orders (id Int32, amount UInt64, "
            "event_time DateTime64(6, 'UTC')) ENGINE = MergeTree ORDER BY id",
            f"INSERT INTO {schema}.raw_orders VALUES (1, 5, '2026-01-01 00:10:00')",
        ),
    )
    files: dict[str, str] = {
        "sqlbuild_project.toml": build_clickhouse_project_toml(
            project_name="microbatch_nullability", schema_name=schema, config=clickhouse_e2e_config
        ),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
            f"    schema: {schema}\n    table: raw_orders\n"
        ),
    }

    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"),
            project_dir=prepare_inline_project(
                tmp_path=tmp_path,
                project_name="microbatch_nullability",
                repo_files={
                    **files,
                    "sql/models/orders.sql": _MICROBATCH_MODEL.replace(
                        "{amount}", test_case.first_amount
                    ),
                },
            ),
        )
        assert first.returncode == 0, first.stdout + first.stderr
        execute_clickhouse_sql(
            config=clickhouse_e2e_config,
            statements=(f"INSERT INTO {schema}.raw_orders VALUES (2, 6, '2026-01-01 01:10:00')",),
        )
        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"),
            project_dir=prepare_inline_project(
                tmp_path=tmp_path,
                project_name="microbatch_nullability",
                repo_files={
                    **files,
                    "sql/models/orders.sql": _MICROBATCH_MODEL.replace(
                        "{amount}", ", nullable false"
                    ),
                },
            ),
        )

        assert second.returncode == 0, second.stdout + second.stderr
        assert fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql=f"SELECT id, amount FROM {schema}.orders ORDER BY id",
        ) == ((1, 5), (2, 6))
        assert (
            fetch_clickhouse_rows(
                config=clickhouse_e2e_config,
                sql="SELECT name, type FROM system.columns "
                f"WHERE database = '{schema}' AND table = 'orders' AND name IN ('id', 'amount') "
                "ORDER BY name",
            )
            == test_case.expected_types
        )
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseKeyNullabilityE2ETestCase(
            description="a sorting key column declared without nullable false stays non-nullable",
            materialized="table, clickhouse (order_by [id])",
            runs=1,
            expected_types=(("amount", "UInt64"), ("id", "Int32"), ("note", "Nullable(String)")),
        ),
        ClickHouseKeyNullabilityE2ETestCase(
            description="an incremental model's key column stays non-nullable on later runs",
            materialized="incremental, incremental_strategy append, clickhouse (order_by [id])",
            runs=2,
            expected_types=(("amount", "UInt64"), ("id", "Int32"), ("note", "Nullable(String)")),
        ),
        ClickHouseKeyNullabilityE2ETestCase(
            description="a key column keeps its type even when the table allows nullable keys",
            materialized="table, clickhouse (order_by [id], "
            "table_settings (allow_nullable_key true))",
            runs=1,
            expected_types=(("amount", "UInt64"), ("id", "Int32"), ("note", "Nullable(String)")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_declared_key_column_when_building_on_clickhouse_then_the_key_stays_buildable(
    test_case: ClickHouseKeyNullabilityE2ETestCase,
    tmp_path: Path,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema: str = build_unique_schema_name(prefix="declared_keys")
    create_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
    try:
        result: subprocess.CompletedProcess[str] = run_declared_nullability_builds(
            materialized=test_case.materialized,
            contract="",
            builds=(
                (
                    "id (type Int32), amount (type UInt64, nullable false), note (type String)",
                    "CAST(7 AS Int32) AS id, CAST(5 AS UInt64) AS amount, 'first' AS note",
                ),
            )
            * test_case.runs,
            project_toml=build_clickhouse_project_toml(
                project_name="declared_keys", schema_name=schema, config=clickhouse_e2e_config
            ),
            types={},
            tmp_path=tmp_path,
        )
        stored: tuple[tuple[object, ...], ...] = fetch_clickhouse_rows(
            config=clickhouse_e2e_config,
            sql="SELECT name, type FROM system.columns "
            f"WHERE database = '{schema}' AND table = 'orders' ORDER BY name",
        )

        assert result.returncode == 0, result.stdout + result.stderr
        assert stored == test_case.expected_types, result.stdout + result.stderr
    finally:
        cleanup_clickhouse_schema(config=clickhouse_e2e_config, schema_name=schema)
