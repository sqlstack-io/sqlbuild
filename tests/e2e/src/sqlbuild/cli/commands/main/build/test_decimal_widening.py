"""E2E coverage: an incremental decimal column widens to hold new values and never narrows."""

from __future__ import annotations

import subprocess
from decimal import Decimal
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import DecimalWideningE2ETestCase
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    DECIMAL_WIDENING_MODEL_PATH,
    decimal_widening_model,
    direct_microbatch_project_toml,
    raw_events_source_yml,
    timestamp_microbatch_model_sql,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_PROJECT_TOML: str = (
    'name = "arrivals"\nadapter = "duckdb"\n[connection]\ndatabase = "arrivals.duckdb"\n'
)
_TYPE_SQL: str = (
    "SELECT data_type FROM information_schema.columns "
    "WHERE table_name = '{table}' AND column_name = '{column}'"
)


@pytest.mark.parametrize(
    "test_case",
    [
        DecimalWideningE2ETestCase(
            description="ignore widens a one-digit decimal to hold 12.25",
            on_schema_change="ignore",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=0,
            expected_type="DECIMAL(4,2)",
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
        ),
        DecimalWideningE2ETestCase(
            description="append_new_columns widens a one-digit decimal to hold 12.25",
            on_schema_change="append_new_columns",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=0,
            expected_type="DECIMAL(4,2)",
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
        ),
        DecimalWideningE2ETestCase(
            description="sync_all_columns widens a one-digit decimal to hold 12.25",
            on_schema_change="sync_all_columns",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=0,
            expected_type="DECIMAL(4,2)",
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
        ),
        DecimalWideningE2ETestCase(
            description="a wider scale keeps the stored integer digits",
            on_schema_change="append_new_columns",
            first_value="12.5",
            second_value="1.25",
            expected_exit_code=0,
            expected_type="DECIMAL(4,2)",
            expected_rows=((Decimal("1.25"),), (Decimal("12.50"),)),
        ),
        DecimalWideningE2ETestCase(
            description="sync_all_columns never narrows a decimal that holds the new values",
            on_schema_change="sync_all_columns",
            first_value="12.25",
            second_value="1.5",
            expected_exit_code=0,
            expected_type="DECIMAL(4,2)",
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
        ),
        DecimalWideningE2ETestCase(
            description="fail still stops on a decimal that needs more room",
            on_schema_change="fail",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=1,
            expected_type="DECIMAL(2,1)",
            expected_rows=((Decimal("1.5"),),),
            expected_fragment="on_schema_change is set to fail",
        ),
        DecimalWideningE2ETestCase(
            description="a widening past 38 digits is refused, not rounded",
            on_schema_change="append_new_columns",
            first_value="1.5",
            second_value="CAST(7 AS DECIMAL(38,0))",
            expected_exit_code=1,
            expected_type="DECIMAL(2,1)",
            expected_rows=((Decimal("1.5"),),),
            expected_fragment="it would need 39 digits with 1 after the point, more than 38",
        ),
        DecimalWideningE2ETestCase(
            description="a value that needs more room than its declared decimal is refused, not rounded",
            on_schema_change="append_new_columns",
            first_value="CAST(1.5 AS DECIMAL(4,1))",
            second_value="12.25",
            expected_exit_code=1,
            expected_type="DECIMAL(4,1)",
            expected_rows=((Decimal("1.5"),),),
            expected_fragment="column 'amount' inferred as DECIMAL(4,2) but declared type is DECIMAL(4,1)",
            columns_config="  columns (amount (type DECIMAL(4,1))),\n",
            second_columns_config="  columns (amount (type DECIMAL(4,1))),\n",
        ),
        DecimalWideningE2ETestCase(
            description="an edited declared decimal becomes the type it now declares",
            on_schema_change="sync_all_columns",
            first_value="CAST(1.5 AS DECIMAL(4,1))",
            second_value="12.25",
            expected_exit_code=0,
            expected_type="DECIMAL(4,2)",
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
            columns_config="  columns (amount (type DECIMAL(4,1))),\n",
            second_columns_config="  columns (amount (type DECIMAL(4,2))),\n",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_incremental_decimal_when_new_values_need_more_room_then_it_widens(
    test_case: DecimalWideningE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="arrivals",
        repo_files={"sqlbuild_project.toml": _PROJECT_TOML},
    )
    model: Path = project_dir / DECIMAL_WIDENING_MODEL_PATH
    model.parent.mkdir(parents=True, exist_ok=True)
    _ = model.write_text(
        decimal_widening_model(
            test_case, value=test_case.first_value, columns_config=test_case.columns_config
        ),
        encoding="utf-8",
    )
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    _ = model.write_text(
        decimal_widening_model(
            test_case, value=test_case.second_value, columns_config=test_case.second_columns_config
        ),
        encoding="utf-8",
    )

    second: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    db_path: Path = project_dir / "arrivals.duckdb"
    assert second.returncode == test_case.expected_exit_code, second.stdout + second.stderr
    assert test_case.expected_fragment in second.stdout + second.stderr
    assert query_duckdb(
        db_path=db_path, sql=_TYPE_SQL.format(table="arrivals", column="amount")
    ) == [(test_case.expected_type,)]
    assert (
        tuple(query_duckdb(db_path=db_path, sql="SELECT amount FROM main.arrivals ORDER BY 1"))
        == test_case.expected_rows
    )


@pytest.mark.parametrize(
    "test_case",
    [
        DecimalWideningE2ETestCase(
            description="a microbatch decimal widens when its source widens",
            on_schema_change="append_new_columns",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=0,
            expected_type="DECIMAL(4,2)",
            expected_rows=((1, Decimal("1.50")), (2, Decimal("12.25"))),
        ),
        DecimalWideningE2ETestCase(
            description="a declared microbatch decimal keeps its type when its source widens",
            on_schema_change="append_new_columns",
            first_value="1.5",
            second_value="12.25",
            expected_exit_code=0,
            expected_type="DECIMAL(4,1)",
            expected_rows=((1, Decimal("1.5")), (2, Decimal("12.3"))),
            columns_config=(
                "columns (id (type INTEGER), event_time (type TIMESTAMP), "
                "value (type DECIMAL(4,1))),"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_microbatch_decimal_when_source_widens_then_target_widens(
    test_case: DecimalWideningE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="widened_batches",
        repo_files={
            "sqlbuild_project.toml": direct_microbatch_project_toml(
                project_name="widened_batches", database_name="batches.duckdb", settings_toml=""
            ),
            "sql/sources/raw.yml": raw_events_source_yml(),
            "sql/models/orders.sql": timestamp_microbatch_model_sql(
                value_expression="payload",
                batch_concurrency=1,
                replay_policy="forward",
                extra_config=(
                    f"on_schema_change {test_case.on_schema_change}, {test_case.columns_config}"
                ),
            ),
        },
    )
    db_path: Path = project_dir / "batches.duckdb"
    execute_duckdb(
        db_path=db_path,
        sql=(
            "CREATE TABLE raw_events (id INTEGER, event_time TIMESTAMP, payload DECIMAL(2,1)); "
            f"INSERT INTO raw_events VALUES (1, '2026-01-01 00:15:00', {test_case.first_value})"
        ),
    )
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    execute_duckdb(
        db_path=db_path,
        sql=(
            "ALTER TABLE raw_events ALTER payload TYPE DECIMAL(4,2); "
            f"INSERT INTO raw_events VALUES (2, '2026-01-01 02:15:00', {test_case.second_value})"
        ),
    )

    second: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert second.returncode == test_case.expected_exit_code, second.stdout + second.stderr
    assert query_duckdb(db_path=db_path, sql=_TYPE_SQL.format(table="orders", column="value")) == [
        (test_case.expected_type,)
    ]
    assert (
        tuple(query_duckdb(db_path=db_path, sql="SELECT id, value FROM main.orders ORDER BY id"))
        == test_case.expected_rows
    )
