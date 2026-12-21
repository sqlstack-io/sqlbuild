"""CLI e2e coverage: a DuckDB schema named like a database the connection sees stops the compile."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import CatalogSchemaTestCase
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/catalog_schemas"
_SHOP_ORDERS: str = "sql/models/shop/shop_orders.sql"
_DAILY_ORDERS: str = "sql/models/orders/daily_orders.sql"
_CUSTOMER_COUNT: str = "sql/models/orders/customer_count.sql"
_ORDER_CODES: tuple[str, ...] = ("sql/seeds/order_codes.csv", "sql/seeds/order_codes.yml")
_SHOP_SOURCE: str = "sql/sources/shop.yml"
_FILE_FIX: str = (
    "Rename the schema, or rename the database file so its name up to the first dot differs."
)


@pytest.mark.parametrize(
    "test_case",
    (
        CatalogSchemaTestCase(
            description="a model schema named like the database file",
            connection_toml='database = "shop.duckdb"\n',
            database_file="shop.duckdb",
            fixture_files=(_SHOP_ORDERS,),
            expected_exit_code=1,
            expected_error=(
                "error[S107]: The model 'shop_orders' uses schema 'shop', which has the name of "
                "the DuckDB database 'shop' (case is ignored), so DuckDB cannot tell whether "
                f"'shop.<name>' means the schema or the database. {_FILE_FIX}"
            ),
        ),
        CatalogSchemaTestCase(
            description="the database is named up to the first dot of its file, ignoring case",
            connection_toml='database = "Shop.v2.duckdb"\n',
            database_file="Shop.v2.duckdb",
            fixture_files=(_SHOP_ORDERS,),
            expected_exit_code=1,
            expected_error=(
                "error[S107]: The model 'shop_orders' uses schema 'shop', which has the name of "
                "the DuckDB database 'Shop' (case is ignored)"
            ),
        ),
        CatalogSchemaTestCase(
            description="a seed schema named like an attached database's alias",
            connection_toml=(
                'database = "warehouse.duckdb"\n\n'
                '[[connection.attach]]\npath = "lake.duckdb"\nalias = "raw"\n'
            ),
            database_file="warehouse.duckdb",
            fixture_files=_ORDER_CODES,
            expected_exit_code=1,
            expected_error=(
                "error[S107]: The seed 'order_codes' uses schema 'raw', which has the name of the "
                "DuckDB database 'raw' (case is ignored), so DuckDB cannot tell whether "
                "'raw.<name>' means the schema or the database. Rename the schema, or set a "
                "different alias on the attached database."
            ),
        ),
        CatalogSchemaTestCase(
            description="an attached database without an alias is named after its file",
            connection_toml=(
                'database = "warehouse.duckdb"\n\n[[connection.attach]]\npath = "Raw.v1.duckdb"\n'
            ),
            database_file="warehouse.duckdb",
            fixture_files=_ORDER_CODES,
            expected_exit_code=1,
            expected_error=(
                "error[S107]: The seed 'order_codes' uses schema 'raw', which has the name of the "
                "DuckDB database 'Raw' (case is ignored)"
            ),
        ),
        CatalogSchemaTestCase(
            description="a source without a database reads the schema a model writes",
            connection_toml='database = "shop.duckdb"\n',
            database_file="shop.duckdb",
            fixture_files=(_SHOP_ORDERS, _CUSTOMER_COUNT, _SHOP_SOURCE),
            expected_exit_code=1,
            expected_error=(
                "error[S107]: The source 'shop_customers' reads schema 'shop', which model "
                "'shop_orders' writes and which has the name of the DuckDB database 'shop' (case "
                "is ignored), so DuckDB cannot tell whether 'shop.<name>' means the schema or the "
                f"database. {_FILE_FIX} Or set database on the source to the database that holds "
                "it."
            ),
        ),
        CatalogSchemaTestCase(
            description="a model that names the connection's database still makes a source ambiguous",
            connection_toml='database = "shop.duckdb"\n',
            database_file="shop.duckdb",
            fixture_files=(_SHOP_ORDERS, _CUSTOMER_COUNT, _SHOP_SOURCE),
            replacements={_SHOP_ORDERS: ("schema shop", "database SHOP, schema shop")},
            expected_exit_code=1,
            expected_error=(
                "error[S107]: The source 'shop_customers' reads schema 'shop', which model "
                "'shop_orders' writes"
            ),
        ),
        CatalogSchemaTestCase(
            description="a source reads the database's main schema when no model writes its schema",
            connection_toml='database = "shop.duckdb"\n',
            database_file="shop.duckdb",
            fixture_files=(_CUSTOMER_COUNT, _SHOP_SOURCE),
            warehouse_setup=(
                ("shop.duckdb", "CREATE TABLE main.customers AS SELECT 1 AS customer_id"),
            ),
            expected_exit_code=0,
            expected_error="",
            expected_rows={"SELECT customers FROM orders.customer_count": [(1,)]},
        ),
        CatalogSchemaTestCase(
            description="a source reads an attached database through its alias",
            connection_toml=(
                'database = "shop.duckdb"\n\n'
                '[[connection.attach]]\npath = "lake.duckdb"\nalias = "raw"\n'
            ),
            database_file="shop.duckdb",
            fixture_files=(_CUSTOMER_COUNT, _SHOP_SOURCE),
            replacements={_SHOP_SOURCE: ("schema: shop", "schema: raw")},
            warehouse_setup=(
                (
                    "lake.duckdb",
                    "CREATE TABLE main.customers AS SELECT * FROM range(2) AS t(customer_id)",
                ),
            ),
            expected_exit_code=0,
            expected_error="",
            expected_rows={"SELECT customers FROM orders.customer_count": [(2,)]},
        ),
        CatalogSchemaTestCase(
            description="a model schema named like a database every DuckDB connection has",
            connection_toml='database = "warehouse.duckdb"\n',
            database_file="warehouse.duckdb",
            fixture_files=(_SHOP_ORDERS,),
            replacements={_SHOP_ORDERS: ("schema shop", "schema Temp")},
            expected_exit_code=1,
            expected_error=(
                "error[S107]: The model 'shop_orders' uses schema 'Temp', which has the name of "
                "the DuckDB database 'temp' (case is ignored), so DuckDB cannot tell whether "
                "'Temp.<name>' means the schema or the database. DuckDB reserves this name, so "
                "rename the schema."
            ),
        ),
        CatalogSchemaTestCase(
            description="a schema named memory builds on a connection to a database file",
            connection_toml='database = "warehouse.duckdb"\n',
            database_file="warehouse.duckdb",
            fixture_files=(_SHOP_ORDERS,),
            replacements={_SHOP_ORDERS: ("schema shop", "schema memory")},
            expected_exit_code=0,
            expected_error="",
            expected_rows={"SELECT order_id FROM memory.shop_orders": [(1,)]},
        ),
        CatalogSchemaTestCase(
            description="other schemas build, and a source that names its database is left alone",
            connection_toml='database = "shop.duckdb"\n',
            database_file="shop.duckdb",
            fixture_files=(_DAILY_ORDERS, _SHOP_SOURCE),
            replacements={
                _SHOP_SOURCE: ("    schema: shop\n", "    database: shop\n    schema: shop\n")
            },
            expected_exit_code=0,
            expected_error="",
            expected_rows={"SELECT order_id FROM orders.daily_orders": [(2,)]},
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_schema_named_like_a_database_when_building_then_compile_refuses_it(
    test_case: CatalogSchemaTestCase, tmp_path: Path
) -> None:
    files: dict[str, str] = {}
    for relative in test_case.fixture_files:
        old, new = test_case.replacements.get(relative, ("", ""))
        files[relative] = (_FIXTURE / relative).read_text(encoding="utf-8").replace(old, new)
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="catalog_schemas",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "catalog_schemas"\nadapter = "duckdb"\n\n'
                f"[connection]\n{test_case.connection_toml}"
            ),
            **files,
        },
    )
    for database_file, sql in test_case.warehouse_setup:
        execute_duckdb(db_path=project_dir / database_file, sql=sql)

    compiled: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"), project_dir=project_dir
    )
    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    for result in (compiled, built):
        output: str = result.stdout + result.stderr
        assert result.returncode == test_case.expected_exit_code, output
        assert test_case.expected_error in result.stderr, output
    assert (project_dir / test_case.database_file).exists() == (test_case.expected_exit_code == 0)
    for sql, rows in test_case.expected_rows.items():
        assert query_duckdb(db_path=project_dir / test_case.database_file, sql=sql) == rows, sql


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
