"""Real-warehouse e2e: a ClickHouse decimal widens in place unless a table key uses it."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse._test_types import (
    ClickHouseDecimalWideningE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.clickhouse.helpers import (
    build_clickhouse_project_toml,
    build_unique_schema_name,
    cleanup_clickhouse_schema,
    create_clickhouse_schema,
    fetch_clickhouse_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    run_sqb,
    stringify_warehouse_rows,
)

_MODEL: str = (
    "MODEL (description 'Arrivals.', materialized incremental, incremental_strategy append,\n"
    "  clickhouse (order_by [{order_by}]));\n\n"
    "SELECT toInt64({order_id}) AS order_id, CAST({value} AS {column_type}) "
    "AS amount\n"
)


@pytest.mark.parametrize(
    "test_case",
    [
        ClickHouseDecimalWideningE2ETestCase(
            description="a decimal outside the sorting key widens in place",
            order_by="order_id",
            column_type="Decimal({precision}, {scale})",
            widened_column_type="Decimal({precision}, {scale})",
            widened_value="'12.25'",
            expected_return_code=0,
            expected_fragment="Completed successfully",
            expected_type="Decimal(4, 2)",
            expected_rows=(("1", "1.50"), ("2", "12.25")),
        ),
        ClickHouseDecimalWideningE2ETestCase(
            description="a decimal in the sorting key is refused, naming the key",
            order_by="order_id, amount",
            column_type="Decimal({precision}, {scale})",
            widened_column_type="Decimal({precision}, {scale})",
            widened_value="'12.25'",
            expected_return_code=1,
            expected_fragment=(
                "cannot alter them in place: the sorting key and primary key use amount"
            ),
            expected_type="Decimal(2, 1)",
            expected_rows=(("1", "1.5"),),
        ),
        ClickHouseDecimalWideningE2ETestCase(
            description="a nullable decimal widens in place and stays nullable",
            order_by="order_id",
            column_type="Nullable(Decimal({precision}, {scale}))",
            widened_column_type="Nullable(Decimal({precision}, {scale}))",
            widened_value="'12.25'",
            expected_return_code=0,
            expected_fragment="Completed successfully",
            expected_type="Nullable(Decimal(4, 2))",
            expected_rows=(("1", "1.50"), ("2", "12.25")),
        ),
        ClickHouseDecimalWideningE2ETestCase(
            description="a decimal widened by a nullable delta becomes nullable",
            order_by="order_id",
            column_type="Decimal({precision}, {scale})",
            widened_column_type="Nullable(Decimal({precision}, {scale}))",
            widened_value="NULL",
            expected_return_code=0,
            expected_fragment="Completed successfully",
            expected_type="Nullable(Decimal(4, 2))",
            expected_rows=(("1", "1.50"), ("2", None)),
        ),
        ClickHouseDecimalWideningE2ETestCase(
            description="a narrower nullable decimal delta still makes the column nullable",
            order_by="order_id",
            column_type="Decimal(4, 2)",
            widened_column_type="Nullable(Decimal(2, 1))",
            widened_value="NULL",
            expected_return_code=0,
            expected_fragment="Completed successfully",
            expected_type="Nullable(Decimal(4, 2))",
            expected_rows=(("1", "1.50"), ("2", None)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_appended_decimal_when_new_values_need_more_room_then_key_columns_are_refused(
    tmp_path: Path,
    test_case: ClickHouseDecimalWideningE2ETestCase,
    clickhouse_e2e_config: dict[str, object],
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqb_widening")
    config: dict[str, object] = clickhouse_e2e_config
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="clickhouse_widening",
        repo_files={
            "sqlbuild_project.toml": build_clickhouse_project_toml(
                project_name="clickhouse_widening", schema_name=schema_name, config=config
            ),
            "sql/models/arrivals.sql": _MODEL.format(
                order_by=test_case.order_by,
                order_id=1,
                value="'1.5'",
                column_type=test_case.column_type.format(precision=2, scale=1),
            ),
        },
    )
    create_clickhouse_schema(config=config, schema_name=schema_name)
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        _ = (project_dir / "sql" / "models" / "arrivals.sql").write_text(
            _MODEL.format(
                order_by=test_case.order_by,
                order_id=2,
                value=test_case.widened_value,
                column_type=test_case.widened_column_type.format(precision=4, scale=2),
            ),
            encoding="utf-8",
        )

        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert second.returncode == test_case.expected_return_code, second.stdout + second.stderr
        assert test_case.expected_fragment in second.stdout + second.stderr
        assert fetch_clickhouse_rows(
            config=config,
            sql=(
                f"SELECT type FROM system.columns WHERE database = '{schema_name}' "
                "AND table = 'arrivals' AND name = 'amount'"
            ),
        ) == ((test_case.expected_type,),)
        assert (
            stringify_warehouse_rows(
                fetch_clickhouse_rows(
                    config=config,
                    sql=f"SELECT order_id, amount FROM {schema_name}.arrivals ORDER BY order_id",
                )
            )
            == test_case.expected_rows
        )
    finally:
        cleanup_clickhouse_schema(config=config, schema_name=schema_name)
