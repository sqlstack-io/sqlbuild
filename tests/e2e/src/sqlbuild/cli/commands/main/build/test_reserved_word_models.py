"""E2E coverage that models named after reserved words build, rebuild and read like any other."""

from __future__ import annotations

import json
import subprocess
from decimal import Decimal
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    ReservedWordModelsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)

_RESERVED_WORD_MODELS: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/reserved_word_models"
_RESERVED_WORD_MODEL_FILES: tuple[str, ...] = (
    "sqlbuild_project.toml",
    "sql/sources/raw.yml",
    "sql/models/inner.sql",
    "sql/models/order.sql",
    "sql/models/order_totals.sql",
    "sql/models/orders.sql",
    "sql/models/select.sql",
)

# The six models build concurrently and share the run's catalog listing, its transactions and the
# fingerprint table's creation, so whichever model needs one first runs it: `orders` may run
# any of these or none, on either build, but no other statement besides its own writes.
_SHARED_STATEMENTS: frozenset[tuple[str, str]] = frozenset(
    {
        ("BEGIN", "BEGIN"),
        ("COMMIT", "COMMIT"),
        (
            "SELECT",
            "SELECT table_name, table_schema, table_type FROM information_schema.tables "
            "WHERE 1=1 AND table_schema IN ('main') AND table_catalog = current_database()",
        ),
        (
            "SELECT",
            "SELECT 1 FROM (SELECT count(*) FILTER (WHERE table_name = 'orders') AS matched "
            "FROM information_schema.tables WHERE true AND table_schema = 'main' "
            "AND table_catalog = current_database()) WHERE matched > 0",
        ),
        (
            "SELECT",
            "SELECT 1 FROM (SELECT count(*) FILTER (WHERE view_name = 'orders') AS matched "
            "FROM duckdb_views() WHERE NOT internal AND schema_name = 'main' "
            "AND database_name = current_database()) WHERE matched > 0",
        ),
        (
            "CREATE",
            "CREATE TABLE IF NOT EXISTS main._sqlbuild_fingerprints (node_type VARCHAR NOT NULL, "
            "node_name VARCHAR NOT NULL, target_database VARCHAR, target_schema VARCHAR, "
            "target_name VARCHAR, run_id VARCHAR NOT NULL, definition_hash VARCHAR NOT NULL, "
            "version_hash VARCHAR NOT NULL, schema_fingerprint VARCHAR NOT NULL, "
            "definition_b64 VARCHAR NOT NULL, metadata_json_b64 VARCHAR NOT NULL, "
            "ts TIMESTAMP NOT NULL, event_id VARCHAR)",
        ),
    }
)
_ORDERS_STATEMENTS: str = (
    "SELECT s.statement_kind, a.text FROM statements AS s JOIN artifacts AS a "
    "ON a.statement_id = s.statement_id AND a.role = 'executed_sql' "
    "WHERE s.resource_name = 'orders' AND s.statement_kind <> 'INSERT' "
)
_SHARED_CONDITION: str = (
    "(s.statement_kind IN ('SELECT', 'BEGIN', 'COMMIT') OR a.text LIKE '%sqlbuild_fingerprints%')"
)
_WRITES_SQL: str = f"{_ORDERS_STATEMENTS}AND NOT {_SHARED_CONDITION} ORDER BY s.started_at"
_SHARED_SQL: str = f"{_ORDERS_STATEMENTS}AND {_SHARED_CONDITION}"


@pytest.mark.parametrize(
    "test_case",
    [
        ReservedWordModelsE2ETestCase(
            description="reserved-word models build, read each other and plan nothing on a rebuild",
            expected_plan_reasons=[
                ("inner", "no_change"),
                ("order", "no_change"),
                ("orders", "no_change"),
                ("select", "normal_incremental"),
                ("order_totals", "no_change"),
            ],
            expected_rows={
                '"inner"': [(1, Decimal("5.00")), (3, Decimal("7.50"))],
                '"order"': [(1,), (3,)],
                '"select"': [(1, Decimal("5.00")), (2, Decimal("0.00")), (3, Decimal("7.50"))],
                "order_totals": [(1, Decimal("5.00")), (3, Decimal("7.50"))],
            },
            # The build without reserved-name quoting writes exactly these for `orders`, both
            # builds, in this project with the reserved model names renamed to ordinary ones.
            expected_ordinary_statements=[
                (
                    "CREATE",
                    "CREATE OR REPLACE TABLE main.orders__staging AS SELECT o.id, o.amount FROM main.raw_orders AS o",
                ),
                (
                    "COMMENT",
                    "COMMENT ON TABLE main.orders__staging IS 'Orders, an ordinary model name beside the reserved ones.'",
                ),
                ("ALTER", "ALTER TABLE main.orders__staging RENAME TO orders"),
                (
                    "CREATE",
                    "CREATE OR REPLACE TABLE main.orders__staging AS SELECT o.id, o.amount FROM main.raw_orders AS o",
                ),
                (
                    "COMMENT",
                    "COMMENT ON TABLE main.orders__staging IS 'Orders, an ordinary model name beside the reserved ones.'",
                ),
                ("ALTER", 'ALTER TABLE main.orders RENAME TO "orders__swap_staging"'),
                ("ALTER", "ALTER TABLE main.orders__staging RENAME TO orders"),
                ("ALTER", 'ALTER TABLE main."orders__swap_staging" RENAME TO orders__staging'),
                ("DROP", "DROP TABLE IF EXISTS main.orders__staging"),
            ],
            expected_ordinary_fingerprint=(
                "c25df20e87382e0caafaebc724afaeff447662e4e338bcdb4baabb02be81174a",
                "d1f161df5da7ec641257c97437caee78c3c840f636bceb1e48be545908b48435",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_models_named_after_reserved_words_when_building_twice_then_both_succeed(
    tmp_path: Path, test_case: ReservedWordModelsE2ETestCase
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="reserved_word_models",
        repo_files={
            path: (_RESERVED_WORD_MODELS / path).read_text(encoding="utf-8")
            for path in _RESERVED_WORD_MODEL_FILES
        },
    )
    db_path: Path = project_dir / "shop.duckdb"
    execute_duckdb(
        db_path=db_path,
        sql=(
            "CREATE TABLE main.raw_orders (id INTEGER, amount DECIMAL(10, 2));\n"
            "INSERT INTO main.raw_orders VALUES (1, 5.00), (2, 0.00), (3, 7.50);"
        ),
    )

    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("plan", "--json"), project_dir=project_dir
    )
    second: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    writes: subprocess.CompletedProcess[str] = run_sqb(
        command=("recall", "query", "--json", _WRITES_SQL), project_dir=project_dir
    )
    shared: subprocess.CompletedProcess[str] = run_sqb(
        command=("recall", "query", "--json", _SHARED_SQL), project_dir=project_dir
    )

    assert first.returncode == 0, first.stdout + first.stderr
    assert plan.returncode == 0, plan.stdout + plan.stderr
    assert second.returncode == 0, second.stdout + second.stderr
    planned: list[tuple[str, str]] = [
        (model["name"], model["reason"]) for model in json.loads(plan.stdout)["models"]
    ]
    assert planned == test_case.expected_plan_reasons
    for relation, rows in test_case.expected_rows.items():
        assert (
            query_duckdb(db_path=db_path, sql=f"SELECT * FROM main.{relation} ORDER BY 1") == rows
        ), relation
    assert writes.returncode == 0, writes.stdout + writes.stderr
    assert shared.returncode == 0, shared.stdout + shared.stderr
    statements: list[tuple[str, str]] = [
        (kind, text) for kind, text in json.loads(writes.stdout)["rows"]
    ]
    assert statements == test_case.expected_ordinary_statements
    assert {(kind, text) for kind, text in json.loads(shared.stdout)["rows"]} <= _SHARED_STATEMENTS
    assert query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT DISTINCT definition_hash, version_hash FROM main._sqlbuild_fingerprints "
            "WHERE node_name = 'orders'"
        ),
    ) == [test_case.expected_ordinary_fingerprint]
