"""Real-warehouse e2e: a Delta decimal widens in place when allowed, else rebuilds keeping access."""

from __future__ import annotations

import subprocess
from decimal import Decimal
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.databricks._test_types import (
    DatabricksDecimalWideningE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.databricks.helpers import (
    build_databricks_project_toml,
    cleanup_databricks_schema,
    databricks_relation_comments,
    execute_databricks_sql,
    fetch_databricks_rows,
    relation_name,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb
from tests.integration.src.sqlbuild.adapters.databricks.helpers import build_unique_schema_name

_MODEL: str = (
    "MODEL (description 'Arrivals.', materialized incremental, incremental_strategy append,\n"
    "  columns (amount (description 'Amount paid.')));\n\n"
    "SELECT CAST({value} AS DECIMAL({precision},{scale})) AS amount\n"
)
_COMMENTS: dict[str, object] = {"arrivals": "Arrivals.", "arrivals.amount": "Amount paid."}
_WIDENING: str = "delta.enableTypeWidening"


@pytest.mark.parametrize(
    "test_case",
    [
        DatabricksDecimalWideningE2ETestCase(
            description="a table that enables type widening widens in place",
            table_setup_sql=(f"ALTER TABLE {{table}} SET TBLPROPERTIES ('{_WIDENING}' = 'true')",),
            expected_type="decimal(4,2)",
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
            expected_type_widening="true",
            expected_comments=_COMMENTS,
        ),
        DatabricksDecimalWideningE2ETestCase(
            description=(
                "a table without type widening is rebuilt with its grants, owner and comments, "
                "and never given the property"
            ),
            table_setup_sql=(),
            expected_type="decimal(4,2)",
            expected_rows=((Decimal("1.50"),), (Decimal("12.25"),)),
            expected_type_widening=f"does not have property: {_WIDENING}",
            expected_comments=_COMMENTS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_delta_decimal_when_new_values_need_more_room_then_it_widens_keeping_access(
    tmp_path: Path, test_case: DatabricksDecimalWideningE2ETestCase
) -> None:
    schema_name: str = build_unique_schema_name(prefix="sqlbuild_widening")
    table: str = relation_name(schema_name=schema_name, name="arrivals")
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="databricks_widening",
        repo_files={
            "sqlbuild_project.toml": build_databricks_project_toml(
                project_name="databricks_widening", schema_name=schema_name
            ),
            "sql/models/arrivals.sql": _MODEL.format(value="1.5", precision=2, scale=1),
        },
    )
    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        for statement in (
            *test_case.table_setup_sql,
            "GRANT SELECT ON TABLE {table} TO `account users`",
            "ALTER TABLE {table} OWNER TO `account users`",
        ):
            execute_databricks_sql(schema_name=schema_name, sql=statement.format(table=table))
        _ = (project_dir / "sql" / "models" / "arrivals.sql").write_text(
            _MODEL.format(value="12.25", precision=4, scale=2), encoding="utf-8"
        )

        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )

        assert second.returncode == 0, second.stdout + second.stderr
        described: tuple[tuple[object, ...], ...] = fetch_databricks_rows(
            schema_name=schema_name, sql=f"DESCRIBE TABLE {table}"
        )
        assert described[0][:2] == ("amount", test_case.expected_type)
        assert (
            fetch_databricks_rows(
                schema_name=schema_name, sql=f"SELECT amount FROM {table} ORDER BY 1"
            )
            == test_case.expected_rows
        )
        assert test_case.expected_type_widening in str(
            fetch_databricks_rows(
                schema_name=schema_name, sql=f"SHOW TBLPROPERTIES {table} ('{_WIDENING}')"
            )[0][1]
        )
        assert (
            "account users",
            "SELECT",
        ) in {
            row[:2]
            for row in fetch_databricks_rows(
                schema_name=schema_name, sql=f"SHOW GRANTS ON TABLE {table}"
            )
        }
        assert fetch_databricks_rows(
            schema_name=schema_name,
            sql=(
                "SELECT table_owner FROM information_schema.tables "
                f"WHERE table_schema = '{schema_name}' AND table_name = 'arrivals'"
            ),
        ) == (("account users",),)
        assert databricks_relation_comments(schema_name) == test_case.expected_comments
    finally:
        cleanup_databricks_schema(schema_name=schema_name)
