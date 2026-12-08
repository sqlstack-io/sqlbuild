"""E2E coverage for enforced table and snapshot contracts on DuckDB: listed types and column order."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DeclaredColumnOrderE2ETestCase,
    DeclaredOrderChangeE2ETestCase,
    TableContractTypesE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.build.helpers import (
    built_table_columns,
    declared_order_model,
    declared_order_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

SYNONYM_COLUMNS: str = "order_id (type INT8), amount (type DECIMAL), ordered_at (type DATETIME)"
SOURCE_SQL: str = (
    "SELECT 1::BIGINT AS order_id, 1.5::{amount_type} AS amount, "
    "TIMESTAMP '2026-01-02 03:04:05' AS ordered_at"
)
SNAPSHOT: str = (
    "snapshot, unique_key [order_id], snapshot_strategy timestamp, updated_at ordered_at"
)
REORDERED: str = "order_id (type BIGINT), ordered_at (type TIMESTAMP), amount (type DECIMAL(18,3))"
MICROBATCH: str = (
    "incremental, incremental_strategy delete_insert, incremental_mode microbatch, "
    "microbatch_strategy watermark, cursor_watermark_mode all, cursor ordered_at, "
    "cursor_type timestamp, cursor_grain day, cursor_start '2026-01-01', "
    "cursor_inputs (raw_orders (column ordered_at, roles [filter, watermark])), "
    "batch_size 1d"
)
DECLARED_WITH_NOTE: str = (
    "ordered_at (type TIMESTAMP), order_id (type BIGINT), amount (type DECIMAL(18,3)), "
    "note (type VARCHAR)"
)
LISTED_SELECT: str = 'SELECT order_id, amount, ordered_at FROM __source("raw_orders")\n'
CASE_ONLY_RESPELLED: str = (
    "ordered_at (type TIMESTAMP), Order_ID (type BIGINT), amount (type DECIMAL(18,3))"
)


@pytest.mark.parametrize(
    "test_case",
    (
        TableContractTypesE2ETestCase(
            description="a table declaring synonyms of the listed types builds downstream",
            materialization="table",
            declared_columns=SYNONYM_COLUMNS,
            source_sql=SOURCE_SQL.format(amount_type="DECIMAL(18,3)"),
            expected_returncode=0,
            expected_output="PASS=2",
            expected_downstream_tables=1,
        ),
        TableContractTypesE2ETestCase(
            description="a snapshot declaring synonyms of the listed types builds downstream",
            materialization=SNAPSHOT,
            declared_columns=SYNONYM_COLUMNS,
            source_sql=SOURCE_SQL.format(amount_type="DECIMAL(18,3)"),
            expected_returncode=0,
            expected_output="PASS=2",
            expected_downstream_tables=1,
        ),
        TableContractTypesE2ETestCase(
            description="a snapshot listing a decimal of another precision fails with K010",
            materialization=SNAPSHOT,
            declared_columns=SYNONYM_COLUMNS,
            source_sql=SOURCE_SQL.format(amount_type="DECIMAL(12,2)"),
            expected_returncode=1,
            expected_output=(
                "[K010] model 'orders' runtime contract column 'amount' has type DECIMAL(12,2) "
                "but contract declares DECIMAL"
            ),
            expected_downstream_tables=0,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_enforced_contract_when_building_then_listed_types_match_as_compile_sees_them(
    test_case: TableContractTypesE2ETestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="table_contract_types",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "table_contract_types"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "warehouse.duckdb"\n'
            ),
            "sql/sources/raw.yml": (
                "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
                "    schema: main\n    table: raw_orders\n"
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Test model orders.',\n"
                f"  materialized {test_case.materialization},\n"
                "  contract enforced,\n"
                f"  columns ({test_case.declared_columns}),\n"
                ");\n\n"
                'SELECT * FROM __source("raw_orders")\n'
            ),
            "sql/models/order_ids.sql": (
                "MODEL (description 'Test model order_ids.', materialized table);\n\n"
                'SELECT order_id FROM __ref("orders")\n'
            ),
        },
    )
    execute_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=f"CREATE TABLE main.raw_orders AS {test_case.source_sql}",
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"),
        project_dir=project_dir,
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_returncode, output
    assert test_case.expected_output in output, output
    assert query_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql="SELECT COUNT(*) FROM information_schema.tables WHERE table_name = 'order_ids'",
    ) == [(test_case.expected_downstream_tables,)]


@pytest.mark.parametrize(
    "test_case",
    (
        DeclaredColumnOrderE2ETestCase(
            description="a table listing its columns in another order",
            materialization="table",
            model_sql=LISTED_SELECT,
            expected_columns=("ordered_at", "order_id", "amount"),
        ),
        DeclaredColumnOrderE2ETestCase(
            description="a table selecting every column of a source",
            materialization="table",
            model_sql='SELECT * FROM __source("raw_orders")\n',
            expected_columns=("ordered_at", "order_id", "amount"),
        ),
        DeclaredColumnOrderE2ETestCase(
            description="a declared name differing only in case takes the declared spelling",
            materialization="table",
            model_sql=LISTED_SELECT,
            expected_columns=("ordered_at", "Order_ID", "amount"),
            declared_columns=(
                "ordered_at (type TIMESTAMP), Order_ID (type BIGINT), amount (type DECIMAL(18,3))"
            ),
        ),
        DeclaredColumnOrderE2ETestCase(
            description="a declared order matching the query still takes the declared spelling",
            materialization="table",
            model_sql=LISTED_SELECT,
            expected_columns=("Order_ID", "amount", "ordered_at"),
            declared_columns=(
                "Order_ID (type BIGINT), amount (type DECIMAL(18,3)), ordered_at (type TIMESTAMP)"
            ),
        ),
        DeclaredColumnOrderE2ETestCase(
            description="a model ending in a line comment",
            materialization="table",
            model_sql='SELECT order_id, amount, ordered_at FROM __source("raw_orders") -- last',
            expected_columns=("ordered_at", "order_id", "amount"),
        ),
        DeclaredColumnOrderE2ETestCase(
            description="a model ending in a semicolon",
            materialization="table",
            model_sql=LISTED_SELECT.rstrip() + ";\n",
            expected_columns=("ordered_at", "order_id", "amount"),
        ),
        DeclaredColumnOrderE2ETestCase(
            description="a source column missing from its declaration still fails with K009",
            materialization="table",
            model_sql='SELECT * FROM __source("raw_orders")\n',
            expected_columns=(),
            extra_source_columns=", 'gift' AS note",
            expected_returncode=1,
            expected_output="[K009]",
        ),
        DeclaredColumnOrderE2ETestCase(
            description="a table selecting every column of a source that declares none",
            materialization="table",
            model_sql='SELECT * FROM __source("raw_orders")\n',
            expected_columns=("ordered_at", "order_id", "amount"),
            source_columns="",
        ),
        DeclaredColumnOrderE2ETestCase(
            description="an incremental selecting every column of a source that declares none",
            materialization="incremental, incremental_strategy merge, unique_key order_id",
            model_sql='SELECT * FROM __source("raw_orders")\n',
            expected_columns=("ordered_at", "order_id", "amount"),
            source_columns="",
        ),
        DeclaredColumnOrderE2ETestCase(
            description="an undeclared source's column the contract doesn't declare fails with K009",
            materialization="table",
            model_sql='SELECT * FROM __source("raw_orders")\n',
            expected_columns=(),
            extra_source_columns=", 'gift' AS note",
            source_columns="",
            expected_returncode=1,
            expected_output="[K009]",
        ),
        DeclaredColumnOrderE2ETestCase(
            description="a declared column an undeclared source lacks fails a table with K008",
            materialization="table",
            model_sql='SELECT * FROM __source("raw_orders")\n',
            expected_columns=(),
            declared_columns=DECLARED_WITH_NOTE,
            source_columns="",
            expected_returncode=1,
            expected_output="[K008]",
        ),
        DeclaredColumnOrderE2ETestCase(
            description="a declared column an undeclared source lacks fails a microbatch with K008",
            materialization=MICROBATCH,
            model_sql='SELECT * FROM __source("raw_orders")\n',
            expected_columns=(),
            declared_columns=DECLARED_WITH_NOTE,
            source_columns="",
            expected_returncode=1,
            expected_output="[K008]",
        ),
        DeclaredColumnOrderE2ETestCase(
            description="an incremental's first build",
            materialization="incremental, incremental_strategy merge, unique_key order_id",
            model_sql=LISTED_SELECT,
            expected_columns=("ordered_at", "order_id", "amount"),
        ),
        DeclaredColumnOrderE2ETestCase(
            description="a microbatch's first build",
            materialization=MICROBATCH,
            model_sql=LISTED_SELECT,
            expected_columns=("ordered_at", "order_id", "amount"),
        ),
        DeclaredColumnOrderE2ETestCase(
            description="a snapshot's first build, validity columns last",
            materialization=SNAPSHOT,
            model_sql=LISTED_SELECT,
            expected_columns=("ordered_at", "order_id", "amount", "valid_from", "valid_to"),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_contract_declaring_another_order_when_creating_then_declared_columns_lead(
    test_case: DeclaredColumnOrderE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = declared_order_project(
        tmp_path=tmp_path,
        materialization=test_case.materialization,
        model_sql=test_case.model_sql,
        extra_source_columns=test_case.extra_source_columns,
        declared_columns=test_case.declared_columns,
        source_columns=test_case.source_columns,
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_returncode, output
    assert test_case.expected_output in output, output
    assert built_table_columns(project_dir=project_dir) == test_case.expected_columns


@pytest.mark.parametrize(
    "test_case",
    (
        DeclaredOrderChangeE2ETestCase(
            description="a built incremental keeps merging and keeps its columns",
            materialization="incremental, incremental_strategy merge, unique_key order_id",
            reordered_columns=REORDERED,
            expected_action="incremental_merge",
            expected_columns=("ordered_at", "order_id", "amount"),
        ),
        DeclaredOrderChangeE2ETestCase(
            description="a built incremental declared again with a key differing only in case",
            materialization="incremental, incremental_strategy merge, unique_key order_id",
            reordered_columns=CASE_ONLY_RESPELLED,
            expected_action="incremental_merge",
            expected_columns=("ordered_at", "order_id", "amount"),
        ),
        DeclaredOrderChangeE2ETestCase(
            description="a built snapshot declared again with a key differing only in case",
            materialization=SNAPSHOT,
            reordered_columns=CASE_ONLY_RESPELLED,
            expected_action="snapshot",
            expected_columns=("ordered_at", "order_id", "amount", "valid_from", "valid_to"),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_built_model_when_only_declared_order_changes_then_table_is_not_rebuilt(
    test_case: DeclaredOrderChangeE2ETestCase, tmp_path: Path
) -> None:
    project_dir: Path = declared_order_project(
        tmp_path=tmp_path, materialization=test_case.materialization, model_sql=LISTED_SELECT
    )
    built: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert built.returncode == 0, built.stdout + built.stderr
    _ = (project_dir / "sql/models/orders.sql").write_text(
        declared_order_model(
            materialization=test_case.materialization,
            columns=test_case.reordered_columns,
            model_sql=LISTED_SELECT,
        ),
        encoding="utf-8",
    )

    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", "--json"), project_dir=project_dir
    )
    rebuilt: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )

    assert plan.returncode == 0, plan.stdout + plan.stderr
    models: list[dict[str, Any]] = json.loads(plan.stdout)["models"]
    assert [(model["name"], model["action"]) for model in models] == [
        ("orders", test_case.expected_action)
    ]
    assert models[0]["reason"] != "schema_changed", models[0]
    assert not models[0].get("schema_findings"), models[0]
    assert rebuilt.returncode == 0, rebuilt.stdout + rebuilt.stderr
    assert built_table_columns(project_dir=project_dir) == test_case.expected_columns
