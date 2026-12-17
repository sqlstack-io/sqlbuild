"""Real-warehouse e2e: an incremental number widens in place, or rebuilds keeping its access."""

from __future__ import annotations

import subprocess
from decimal import Decimal
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.snowflake._test_types import (
    SnowflakeDecimalWideningE2ETestCase,
    SnowflakeWideningGovernanceE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.snowflake.helpers import (
    build_snowflake_project_toml,
    cleanup_snowflake_schema,
    execute_snowflake_sql,
    fetch_snowflake_rows,
    relation_name,
    snowflake_relation_comments,
    snowflake_table_grants,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import (
    build_snowflake_connection_config,
    build_unique_schema_name,
)

_MODEL: str = (
    "MODEL (description 'Arrivals.', materialized incremental, incremental_strategy append,\n"
    "  columns (amount (description 'Amount paid.')));\n\n"
    "SELECT {value} AS amount\n"
)
_GOVERNED_MODEL: str = (
    "MODEL (description 'Arrivals.', materialized incremental, incremental_strategy append);\n\n"
    "SELECT 1 AS order_id, {value} AS amount\n"
)
_COMMENTS: dict[str, object] = {"arrivals": "Arrivals.", "arrivals.amount": "Amount paid."}


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeDecimalWideningE2ETestCase(
            description="more integer digits widen the column in place",
            first_value="1",
            second_value="10",
            expected_column=("NUMBER", 2, 0),
            expected_rows=((Decimal(1),), (Decimal(10),)),
            expected_grants=("OWNERSHIP|ROLE|{role}", "SELECT|ROLE|{reader}"),
            expected_comments=_COMMENTS,
        ),
        SnowflakeDecimalWideningE2ETestCase(
            description="a wider scale rebuilds the table with its grants and comments",
            first_value="1.5",
            second_value="12.25",
            expected_column=("NUMBER", 4, 2),
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
            expected_grants=("OWNERSHIP|ROLE|{role}", "SELECT|ROLE|{reader}"),
            expected_comments=_COMMENTS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_incremental_number_when_new_values_need_more_room_on_snowflake_then_it_widens(
    tmp_path: Path, test_case: SnowflakeDecimalWideningE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_widening")
    suffix: str = schema_name.rsplit("_", 1)[1]
    config: dict[str, object] = build_snowflake_connection_config(schema=schema_name)
    names: dict[str, str] = {
        "table": relation_name(schema_name=schema_name, name="ARRIVALS"),
        "reader": f"SQB_READER_{suffix}",
        "role": str(config["role"]).upper(),
    }
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_widening",
        repo_files={
            "sqlbuild_project.toml": build_snowflake_project_toml(
                project_name="snowflake_widening", schema_name=schema_name
            ),
            "sql/models/arrivals.sql": _MODEL.format(value=test_case.first_value),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        execute_snowflake_sql(schema_name=schema_name, sql=f'CREATE ROLE "{names["reader"]}"')
        execute_snowflake_sql(
            schema_name=schema_name,
            sql=f'GRANT SELECT ON TABLE {names["table"]} TO ROLE "{names["reader"]}"',
        )
        _ = (project_dir / "sql" / "models" / "arrivals.sql").write_text(
            _MODEL.format(value=test_case.second_value), encoding="utf-8"
        )

        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert second.returncode == 0, second.stdout + second.stderr
        assert fetch_snowflake_rows(
            schema_name=schema_name,
            sql=(
                "SELECT data_type, numeric_precision, numeric_scale FROM information_schema.columns "
                f"WHERE table_schema = '{schema_name}' AND table_name = 'ARRIVALS'"
            ),
        ) == (test_case.expected_column,)
        assert (
            fetch_snowflake_rows(
                schema_name=schema_name, sql=f"SELECT amount FROM {names['table']} ORDER BY 1"
            )
            == test_case.expected_rows
        )
        assert snowflake_table_grants(schema_name=schema_name, name="ARRIVALS") == tuple(
            sorted(tuple(grant.format(**names).split("|")) for grant in test_case.expected_grants)
        )
        assert snowflake_relation_comments(schema_name) == test_case.expected_comments
    finally:
        cleanup_snowflake_schema(schema_name=schema_name)
        execute_snowflake_sql(
            schema_name=schema_name, sql=f'DROP ROLE IF EXISTS "{names["reader"]}"'
        )


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeWideningGovernanceE2ETestCase(
            description="a policy or tag on the table refuses the rebuild and names each one",
            setup_sql=(
                "CREATE MASKING POLICY {schema}.MASK_AMOUNT AS (v NUMBER(2,1)) "
                "RETURNS NUMBER(2,1) -> v",
                "CREATE ROW ACCESS POLICY {schema}.ROWS_ALL AS (v NUMBER) RETURNS BOOLEAN -> TRUE",
                "CREATE TAG {schema}.PII",
                "ALTER TABLE {table} MODIFY COLUMN AMOUNT SET MASKING POLICY {schema}.MASK_AMOUNT",
                "ALTER TABLE {table} ADD ROW ACCESS POLICY {schema}.ROWS_ALL ON (ORDER_ID)",
                "ALTER TABLE {table} MODIFY COLUMN AMOUNT SET TAG {schema}.PII = 'amount'",
            ),
            expected_return_code=1,
            expected_fragments=(
                "the rebuild would drop masking policy {schema}.MASK_AMOUNT on column AMOUNT",
                "row access policy {schema}.ROWS_ALL",
                "tags ({schema}.PII='amount') on column AMOUNT",
                "sqb build --full-refresh --select arrivals",
            ),
            expected_column=("NUMBER", 2, 1),
        ),
        SnowflakeWideningGovernanceE2ETestCase(
            description="a tag inherited from the schema stays, so the table rebuilds",
            setup_sql=(
                "CREATE TAG {schema}.DOMAIN",
                "ALTER SCHEMA {schema} SET TAG {schema}.DOMAIN = 'sales'",
            ),
            expected_return_code=0,
            expected_fragments=("Completed successfully",),
            expected_column=("NUMBER", 4, 2),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_governed_snowflake_table_when_a_widening_needs_a_rebuild_then_it_never_drops_policy(
    tmp_path: Path, test_case: SnowflakeWideningGovernanceE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_governed")
    config: dict[str, object] = build_snowflake_connection_config(schema=schema_name)
    names: dict[str, str] = {
        "table": relation_name(schema_name=schema_name, name="ARRIVALS"),
        "schema": f"{config['database']}.{schema_name}",
    }
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_governed",
        repo_files={
            "sqlbuild_project.toml": build_snowflake_project_toml(
                project_name="snowflake_governed", schema_name=schema_name
            ),
            "sql/models/arrivals.sql": _GOVERNED_MODEL.format(value="1.5"),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        for statement in test_case.setup_sql:
            execute_snowflake_sql(schema_name=schema_name, sql=statement.format(**names))
        _ = (project_dir / "sql" / "models" / "arrivals.sql").write_text(
            _GOVERNED_MODEL.format(value="12.25"), encoding="utf-8"
        )

        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        output: str = " ".join((second.stdout + second.stderr).split())
        assert second.returncode == test_case.expected_return_code, output
        for fragment in test_case.expected_fragments:
            assert fragment.format(**names) in output
        assert fetch_snowflake_rows(
            schema_name=schema_name,
            sql=(
                "SELECT data_type, numeric_precision, numeric_scale FROM information_schema.columns "
                f"WHERE table_schema = '{schema_name}' AND table_name = 'ARRIVALS' "
                "AND column_name = 'AMOUNT'"
            ),
        ) == (test_case.expected_column,)
        assert ("ARRIVALS__STAGING",) not in fetch_snowflake_rows(
            schema_name=schema_name,
            sql=(
                "SELECT table_name FROM information_schema.tables "
                f"WHERE table_schema = '{schema_name}'"
            ),
        )
    finally:
        cleanup_snowflake_schema(schema_name=schema_name)
