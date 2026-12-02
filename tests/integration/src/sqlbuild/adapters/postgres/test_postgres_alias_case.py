from __future__ import annotations

from pathlib import Path
from textwrap import dedent
from typing import Any

import pytest

from sqlbuild._native import run_cli
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from tests.integration.src.sqlbuild.adapters.postgres._test_types import (
    PostgresAliasCaseTestCase,
)
from tests.integration.src.sqlbuild.adapters.postgres.helpers import (
    execute_statements,
    fetch_rows,
)

_APPEND: str = """materialized incremental,
  incremental_strategy append,
  cursor ordered_at,
  cursor_type timestamp,
  cursor_grain second,"""
_TABLE: str = "materialized table,"
_ORDERS_MODEL: str = """MODEL (
  description "Orders as they arrive",
  {materialization}
  alias {alias},
);

SELECT id, ordered_at FROM __source("raw_orders")
"""


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresAliasCaseTestCase(
            description="a mixed-case alias is found as the table Postgres folded it to",
            materialization=_APPEND,
            alias="orders_LOG",
            expected_table="orders_log",
        ),
        PostgresAliasCaseTestCase(
            description="a lower-case alias",
            materialization=_APPEND,
            alias="orders_log",
            expected_table="orders_log",
        ),
        PostgresAliasCaseTestCase(
            description="a table model with a mixed-case alias is replaced on its second build",
            materialization=_TABLE,
            alias="orders_LOG",
            expected_table="orders_log",
        ),
        PostgresAliasCaseTestCase(
            description="a quoted table differing only in case is not taken for the model's",
            materialization=_APPEND,
            alias="orders_log",
            expected_table="orders_log",
            existing_tables=("Orders_Log",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_aliased_model_when_built_twice_then_the_second_build_finds_its_table(
    test_case: PostgresAliasCaseTestCase,
    tmp_path: Path,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
    postgres_container_config: dict[str, object],
) -> None:
    execute_statements(
        adapter=adapter,
        connection=connection,
        statements=(
            f"CREATE TABLE {postgres_schema}.raw_orders (id integer, ordered_at timestamp)",
            *(
                f'CREATE TABLE {postgres_schema}."{name}" (id integer)'
                for name in test_case.existing_tables
            ),
            f"INSERT INTO {postgres_schema}.raw_orders VALUES "
            "(1, '2026-01-01 00:00:00'), (2, '2026-01-01 01:00:00')",
        ),
    )
    project_dir: Path = tmp_path / "project"
    (project_dir / "sql" / "sources").mkdir(parents=True)
    (project_dir / "sql" / "models").mkdir(parents=True)
    (project_dir / "sqlbuild_project.toml").write_text(
        dedent(
            f"""
            name = "orders_project"
            adapter = "postgres"
            default_target = "dev"

            [connection]
            host = "{postgres_container_config["host"]}"
            port = {postgres_container_config["port"]}
            dbname = "{postgres_container_config["dbname"]}"
            user = "{postgres_container_config["user"]}"
            password = "{postgres_container_config["password"]}"

            [targets.dev]
            schema = "{postgres_schema}"
            """
        ).lstrip()
    )
    (project_dir / "sql" / "sources" / "raw.yml").write_text(
        "sources:\n  - name: raw_orders\n    description: Raw orders\n"
        f"    schema: {postgres_schema}\n    table: raw_orders\n"
    )
    (project_dir / "sql" / "models" / "orders.sql").write_text(
        _ORDERS_MODEL.format(materialization=test_case.materialization, alias=test_case.alias)
    )
    build: list[str] = ["--project-dir", str(project_dir), "--no-color", "build"]

    first_exit_code: int = run_cli(build)
    execute_statements(
        adapter=adapter,
        connection=connection,
        statements=(f"INSERT INTO {postgres_schema}.raw_orders VALUES (3, '2026-01-01 02:00:00')",),
    )
    second_exit_code: int = run_cli(build)
    tables: tuple[tuple[object, ...], ...] = fetch_rows(
        adapter=adapter,
        connection=connection,
        sql=(
            "SELECT table_name FROM information_schema.tables "
            f"WHERE table_schema = '{postgres_schema}' AND table_name NOT LIKE '\\_sqlbuild%' "
            "ORDER BY table_name"
        ),
    )
    first_rows: tuple[tuple[object, ...], ...] = fetch_rows(
        adapter=adapter,
        connection=connection,
        sql=f"SELECT count(*) FROM {postgres_schema}.{test_case.expected_table} WHERE id = 1",
    )
    new_rows: tuple[tuple[object, ...], ...] = fetch_rows(
        adapter=adapter,
        connection=connection,
        sql=f"SELECT count(*) FROM {postgres_schema}.{test_case.expected_table} WHERE id = 3",
    )

    assert (first_exit_code, second_exit_code) == (0, 0), test_case.description
    assert sorted(str(row[0]) for row in tables) == sorted(
        (test_case.expected_table, "raw_orders", *test_case.existing_tables)
    ), test_case.description
    assert first_rows == ((1,),), test_case.description
    assert new_rows == ((1,),), test_case.description
