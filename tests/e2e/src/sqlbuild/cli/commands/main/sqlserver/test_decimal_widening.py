"""SQL Server E2E: an incremental decimal column widens to hold new values and never narrows."""

from __future__ import annotations

import subprocess
from contextlib import suppress
from decimal import Decimal
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver._test_types import (
    SqlServerDecimalWideningE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.sqlserver.helpers import (
    build_sqlserver_config,
    build_sqlserver_project_toml,
    build_unique_schema_name,
    cleanup_sqlserver_schema,
    ensure_sqlserver_schema_ready,
    execute_sqlserver_sql,
    fetch_sqlserver_rows,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_MODEL: str = (
    "MODEL (description 'Arrivals.', materialized incremental, incremental_strategy append,\n"
    "  on_schema_change {on_schema_change}{model_settings});\n\n"
    "SELECT {value} AS amount\n"
)
_COLUMN_SQL: str = (
    "SELECT DATA_TYPE, NUMERIC_PRECISION, NUMERIC_SCALE, IS_NULLABLE "
    "FROM INFORMATION_SCHEMA.COLUMNS "
    "WHERE TABLE_SCHEMA = '{schema}' AND TABLE_NAME = 'arrivals' AND COLUMN_NAME = 'amount'"
)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlServerDecimalWideningE2ETestCase(
            description="ignore widens a one-digit decimal to hold 12.25 and keeps it NOT NULL",
            on_schema_change="ignore",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=0,
            expected_column=("decimal", 4, 2, "NO"),
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
        ),
        SqlServerDecimalWideningE2ETestCase(
            description="append_new_columns widens a one-digit decimal to hold 12.25",
            on_schema_change="append_new_columns",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=0,
            expected_column=("decimal", 4, 2, "NO"),
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
        ),
        SqlServerDecimalWideningE2ETestCase(
            description="sync_all_columns widens a one-digit decimal to hold 12.25",
            on_schema_change="sync_all_columns",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=0,
            expected_column=("decimal", 4, 2, "NO"),
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
        ),
        SqlServerDecimalWideningE2ETestCase(
            description="a wider scale keeps the stored integer digits",
            on_schema_change="append_new_columns",
            first_value="12.5",
            second_value="1.25",
            expected_exit_code=0,
            expected_column=("decimal", 4, 2, "NO"),
            expected_rows=((Decimal("1.25"),), (Decimal("12.50"),)),
        ),
        SqlServerDecimalWideningE2ETestCase(
            description="sync_all_columns never narrows a decimal that holds the new values",
            on_schema_change="sync_all_columns",
            first_value="12.25",
            second_value="1.5",
            expected_exit_code=0,
            expected_column=("numeric", 4, 2, "NO"),
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
        ),
        SqlServerDecimalWideningE2ETestCase(
            description="fail still stops on a decimal that needs more room",
            on_schema_change="fail",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=1,
            expected_column=("numeric", 2, 1, "NO"),
            expected_rows=((Decimal("1.5"),),),
            expected_fragment="on_schema_change is set to fail",
        ),
        SqlServerDecimalWideningE2ETestCase(
            description="a widening past 38 digits is refused, not rounded",
            on_schema_change="append_new_columns",
            first_value="1.5",
            second_value="CAST(7 AS DECIMAL(38,0))",
            expected_exit_code=1,
            expected_column=("numeric", 2, 1, "NO"),
            expected_rows=((Decimal("1.5"),),),
            expected_fragment="it would need 39 digits with 1 after the point, more than 38",
        ),
        SqlServerDecimalWideningE2ETestCase(
            description="an indexed decimal is refused, naming the index, not altered",
            on_schema_change="append_new_columns",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=1,
            expected_column=("numeric", 2, 1, "NO"),
            expected_rows=((Decimal("1.5"),),),
            expected_fragment=("cannot alter them in place: index ix_arrivals_amount uses amount"),
            table_setup_sql=("CREATE INDEX ix_arrivals_amount ON {table} (amount)",),
        ),
        SqlServerDecimalWideningE2ETestCase(
            description="a decimal a foreign key uses is refused, naming the key, not altered",
            on_schema_change="append_new_columns",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=1,
            expected_column=("numeric", 2, 1, "NO"),
            expected_rows=((Decimal("1.5"),),),
            expected_fragment="cannot alter them in place: foreign key fk_arrivals_amount uses amount",
            table_setup_sql=(
                "CREATE TABLE [{schema}].[amounts] (amount NUMERIC(2,1) NOT NULL PRIMARY KEY)",
                "INSERT INTO [{schema}].[amounts] VALUES (1.5)",
                "ALTER TABLE {table} ADD CONSTRAINT fk_arrivals_amount FOREIGN KEY (amount) "
                "REFERENCES [{schema}].[amounts] (amount)",
            ),
            cleanup_sql=("ALTER TABLE {table} DROP CONSTRAINT IF EXISTS fk_arrivals_amount",),
        ),
        SqlServerDecimalWideningE2ETestCase(
            description="a heap partitioned on the decimal is refused, naming the scheme",
            on_schema_change="append_new_columns",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=1,
            expected_column=("numeric", 2, 1, "NO"),
            expected_rows=((Decimal("1.5"),),),
            expected_fragment="cannot alter them in place: partition scheme ps_",
            model_settings=", sqlserver (index 'heap')",
            table_setup_sql=(
                "CREATE PARTITION FUNCTION [pf_{schema}] (NUMERIC(2,1)) "
                "AS RANGE LEFT FOR VALUES (1.0)",
                "CREATE PARTITION SCHEME [ps_{schema}] AS PARTITION [pf_{schema}] ALL TO ([PRIMARY])",
                "CREATE CLUSTERED INDEX cx_arrivals ON {table} (amount) ON [ps_{schema}] (amount)",
                "DROP INDEX cx_arrivals ON {table} WITH (MOVE TO [ps_{schema}] (amount))",
            ),
            cleanup_sql=(
                "DROP TABLE IF EXISTS {table}",
                "DROP PARTITION SCHEME [ps_{schema}]",
                "DROP PARTITION FUNCTION [pf_{schema}]",
            ),
        ),
        SqlServerDecimalWideningE2ETestCase(
            description="a decimal under a clustered columnstore index widens in place",
            on_schema_change="append_new_columns",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=0,
            expected_column=("decimal", 4, 2, "NO"),
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
            model_settings=", sqlserver (index 'clustered_columnstore')",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_incremental_decimal_when_new_values_need_more_room_on_sqlserver_then_it_widens(
    test_case: SqlServerDecimalWideningE2ETestCase, tmp_path: Path
) -> None:
    config: dict[str, object] = build_sqlserver_config()
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_decimal_widening")
    ensure_sqlserver_schema_ready(schema_name=schema_name, config=config)
    names: dict[str, str] = {"table": f"[{schema_name}].[arrivals]", "schema": schema_name}
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="sqlserver_decimal_widening",
        repo_files={
            "sqlbuild_project.toml": build_sqlserver_project_toml(
                project_name="sqlserver_decimal_widening", schema_name=schema_name, config=config
            ),
            "sql/models/arrivals.sql": _MODEL.format(
                on_schema_change=test_case.on_schema_change,
                model_settings=test_case.model_settings,
                value=test_case.first_value,
            ),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        for statement in test_case.table_setup_sql:
            execute_sqlserver_sql(sql=statement.format(**names), config=config)
        _ = (project_dir / "sql" / "models" / "arrivals.sql").write_text(
            _MODEL.format(
                on_schema_change=test_case.on_schema_change,
                model_settings=test_case.model_settings,
                value=test_case.second_value,
            ),
            encoding="utf-8",
        )

        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert second.returncode == test_case.expected_exit_code, second.stdout + second.stderr
        assert test_case.expected_fragment in second.stdout + second.stderr
        assert fetch_sqlserver_rows(sql=_COLUMN_SQL.format(schema=schema_name), config=config) == (
            test_case.expected_column,
        )
        assert (
            fetch_sqlserver_rows(
                sql=f"SELECT amount FROM [{schema_name}].[arrivals] ORDER BY amount", config=config
            )
            == test_case.expected_rows
        )
    finally:
        for statement in test_case.cleanup_sql:
            with suppress(Exception):
                execute_sqlserver_sql(sql=statement.format(**names), config=config)
        cleanup_sqlserver_schema(schema_name=schema_name, config=config)
