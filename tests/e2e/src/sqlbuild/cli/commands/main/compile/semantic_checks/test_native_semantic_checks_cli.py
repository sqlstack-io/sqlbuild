"""Semantic diagnostics are completed natively with the expected CLI output."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile.semantic_checks._test_types import (
    NativeSemanticChecksCliTestCase,
    SemanticHelpCliTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.compile.semantic_checks.helpers import (
    SemanticRun,
    diagnostic_codes,
    diagnostic_helps,
    diagnostic_notes,
    open_group_files,
    semantic_run,
    wide_integer_orders,
)

_CONFIG: str = (
    'name = "orders_semantics"\nadapter = "duckdb"\n\n[connection]\ndatabase = "orders.duckdb"\n'
)
_SOURCES: str = (
    "sources:\n  - name: raw_orders\n    description: Orders feed.\n    expression: >-\n"
    "      (SELECT 1 AS order_id, 10 AS customer_id, CAST(5 AS DOUBLE) AS amount,\n"
    "      'placed' AS status, TIMESTAMP '2026-01-01 00:00:00' AS ordered_at)\n"
    "    columns:\n      - name: order_id\n        type: BIGINT\n"
    "      - name: customer_id\n        type: BIGINT\n      - name: amount\n        type: DOUBLE\n"
    "      - name: status\n        type: VARCHAR\n      - name: ordered_at\n        type: TIMESTAMP\n"
)
_POSTGRES_CONFIG: str = (
    'name = "orders_semantics"\nadapter = "postgres"\n\n[connection]\n'
    'dbname = "analytics"\nschema = "public"\n'
)
_SQLITE_CONFIG: str = (
    'name = "orders_semantics"\nadapter = "sqlite"\n\n[connection]\npath = "orders.sqlite"\n'
)
_TYPED_ORDERS: str = (
    "sources:\n  - name: raw_orders\n    description: Orders feed.\n    contract: enforced\n"
    "    columns:\n      - name: order_id\n        type: INTEGER\n"
    "      - name: amount\n        type: INTEGER\n"
)
_ORDER_STATUSES: str = (
    "sources:\n  - name: raw_orders\n    description: Orders feed.\n    contract: enforced\n"
    "    columns:\n      - name: customer_id\n        type: INTEGER\n"
    "      - name: amount\n        type: INTEGER\n      - name: status\n        type: TEXT\n"
)
_CLICKHOUSE_CONFIG: str = (
    'name = "orders_semantics"\nadapter = "clickhouse"\ndefault_target = "dev"\n\n'
    '[connection]\nhost = "localhost"\n\n[targets.dev]\nschema = "analytics"\n'
)
_SEQUENCE_CURSOR_MODEL: str = (
    'MODEL (\n  description "Order events",\n  materialized incremental,\n'
    "  incremental_strategy delete_insert,\n  unique_key [order_id],\n"
    "  cursor order_seq,\n  cursor_type timestamp,\n  cursor_grain day,\n"
    "  cursor_inputs (\n    raw_orders order_seq,\n  ),\n);\n\n"
    'SELECT order_id, order_seq FROM __source("raw_orders")\n'
)


_FAILING_FILES: dict[str, str] = {
    "sqlbuild_project.toml": _CONFIG + "\n[settings]\nrequire_sql_analysis = true\n",
    "sql/sources/raw.yml": _SOURCES,
    "sql/models/staging/stg_orders.sql": (
        'MODEL (description "Staged orders");\n\n'
        "SELECT order_id, customer_id, amonut, status + 1 AS status_rank, ordered_at\n"
        'FROM __source("raw_orders")\n'
    ),
    "sql/models/marts/customer_totals.sql": (
        'MODEL (description "Totals per customer");\n\n'
        "SELECT o.customer_id, SUM(o.amount) AS total_amount, MAX(o.status_rank) AS top_rank\n"
        'FROM __ref("stg_orders") AS o\nWHERE o.ordered_at > 5\nGROUP BY o.customer_id\n'
    ),
    "sql/models/marts/customer_labels.sql": (
        'MODEL (description "Labels per customer", sql_analysis false);\n\n'
        "SELECT customer_id, UPPER(labell) AS label\n"
        'FROM __ref("stg_orders")\n'
    ),
}
_METADATA_FILES: dict[str, str] = {
    "sqlbuild_project.toml": _CONFIG,
    "sql/sources/raw.yml": _SOURCES
    + (
        "  - name: raw_events\n    description: Loaded events.\n    managed: true\n"
        "    contract: enforced\n"
        "    columns:\n      - name: event_id\n        type: BIGINT\n"
        "      - name: load_seq\n        type: BIGINT\n"
    ),
    "python/nodes/loaders/raw_events/loader.py": (
        "from sqlbuild.loaders import loader\n\n\n@loader(write_strategy='append', cursor_column='loaded_at')\n"
        "def raw_events(ctx):\n    '''Load events.'''\n"
        "    return [{'event_id': 1, 'load_seq': 1}]\n"
    ),
    "sql/functions/sql/scaled_amount.sql": (
        'FUNCTION (\n  description "Scale an amount",\n'
        "  arguments (p_amount DOUBLE, p_factor INTEGER),\n  returns DOUBLE,\n);\n\n"
        "p_amount * p_factor\n"
    ),
    "sql/models/staging/stg_orders.sql": (
        'MODEL (description "Staged orders");\n\n'
        "SELECT order_id, customer_id, amount, status, ordered_at\n"
        'FROM __source("raw_orders")\n'
    ),
    "sql/models/marts/customer_totals.sql": (
        'MODEL (\n  description "Totals per customer",\n'
        "  materialized incremental,\n  incremental_strategy delete_insert,\n"
        "  unique_key [customer_key],\n  cursor ordered_at,\n  cursor_type integer,\n"
        "  cursor_inputs (\n    stg_orders placed_at,\n  ),\n);\n\n"
        "SELECT o.customer_id, MAX(o.ordered_at) AS ordered_at,\n"
        '  SUM(__udf("scaled_amount")(o.status, 2)) AS scaled_total,\n'
        '  MAX(__udf("scaled_amount")(o.amount)) AS top_amount\n'
        'FROM __ref("stg_orders") AS o\nGROUP BY o.customer_id\n'
    ),
    "tests/unit/test_stg_orders.sql": (
        "TEST();\n\nWITH\n__source__raw_orders AS (\n"
        "  SELECT 1 AS order_id, 10 AS customer_id, CAST(5 AS DOUBLE) AS amount,"
        " 'placed' AS status, TIMESTAMP '2026-01-01' AS ordered_at\n),\n"
        "__expected__stg_orders AS (\n  SELECT 1 AS order_id, 2 AS discount\n)\nSELECT 1\n"
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        NativeSemanticChecksCliTestCase(
            description="a recovered typo, a poisoned type, a comparison and a rejected opt-out",
            files=_FAILING_FILES,
            expected_codes=("B217", "B002", "B212", "P009"),
            expected_notes=(
                "1 downstream uses of stg_orders.amount were not checked because of this error",
                "1 downstream output uses were not type-checked because of this error",
                "o.ordered_at is TIMESTAMP, 5 is INTEGER",
                "raw_orders has: amount, status, ordered_at, customer_id, order_id",
            ),
        ),
        NativeSemanticChecksCliTestCase(
            description="UDF calls, config and cursor references, a source cursor and a SQL test",
            files=_METADATA_FILES,
            expected_codes=("B301", "B102", "B300", "B300", "B301", "B300", "B302"),
            expected_notes=(),
        ),
        NativeSemanticChecksCliTestCase(
            description="a comparison with arithmetic on one side notes only the operand it can type",
            files={
                "sqlbuild_project.toml": _CONFIG,
                "sql/models/days.sql": (
                    'MODEL (description "Days");\n\n'
                    "SELECT DATE '2024-01-02' AS event_date, 'placed' AS label\n"
                ),
                "sql/models/day_before.sql": (
                    'MODEL (description "Labels a day before");\n\n'
                    'SELECT today.event_date\nFROM __ref("days") AS today\n'
                    'LEFT JOIN __ref("days") AS yesterday\n'
                    "  ON yesterday.label = today.event_date - INTERVAL 1 DAY\n"
                ),
            },
            expected_codes=("B217",),
            expected_notes=("label is VARCHAR",),
        ),
        NativeSemanticChecksCliTestCase(
            description="a timestamp cursor on a DuckDB unsigned integer column",
            files={
                "sqlbuild_project.toml": _CONFIG,
                "sql/sources/raw.yml": wide_integer_orders(sequence_type="UBIGINT"),
                "sql/models/order_events.sql": _SEQUENCE_CURSOR_MODEL,
            },
            expected_codes=("B301",),
            expected_notes=(),
        ),
        NativeSemanticChecksCliTestCase(
            description="a timestamp cursor on a ClickHouse Nullable unsigned integer column",
            files={
                "sqlbuild_project.toml": _CLICKHOUSE_CONFIG,
                "sql/sources/raw.yml": wide_integer_orders(sequence_type="Nullable(UInt32)"),
                "sql/models/order_events.sql": _SEQUENCE_CURSOR_MODEL,
            },
            expected_codes=("B301",),
            expected_notes=(),
        ),
        NativeSemanticChecksCliTestCase(
            description="an unqualified group key two sources without columns may both hold",
            files=open_group_files(
                config=_CONFIG,
                select_list="s.carrier_code, c.carrier_code AS listed_code, COUNT(*) AS shipment_count",
            ),
            expected_codes=("B230",),
            expected_notes=(),
        ),
        NativeSemanticChecksCliTestCase(
            description="a PostgreSQL GROUP BY position past the last result column",
            files={
                "sqlbuild_project.toml": _POSTGRES_CONFIG,
                "sql/sources/raw.yml": _TYPED_ORDERS,
                "sql/models/order_ids.sql": (
                    'MODEL (description "Order ids");\n\n'
                    'SELECT order_id FROM __source("raw_orders") GROUP BY 2\n'
                ),
            },
            expected_codes=("B281",),
            expected_notes=(),
        ),
        NativeSemanticChecksCliTestCase(
            description="PostgreSQL VALUES rows of different lengths",
            files={
                "sqlbuild_project.toml": _POSTGRES_CONFIG,
                "sql/models/order_pairs.sql": (
                    'MODEL (description "Order pairs");\n\n'
                    "SELECT a, b FROM (VALUES (1, 2), (3)) AS v (a, b)\n"
                ),
            },
            expected_codes=("B275",),
            expected_notes=(),
        ),
        NativeSemanticChecksCliTestCase(
            description="a SQLite result column holding a row value",
            files={
                "sqlbuild_project.toml": _SQLITE_CONFIG,
                "sql/sources/raw.yml": _TYPED_ORDERS,
                "sql/models/order_rows.sql": (
                    'MODEL (description "Order rows");\n\n'
                    'SELECT (order_id, amount) AS pair FROM __source("raw_orders")\n'
                ),
            },
            expected_codes=("B248",),
            expected_notes=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_failing_project_when_compiling_then_diagnostics_are_reported(
    test_case: NativeSemanticChecksCliTestCase, tmp_path: Path
) -> None:
    run: SemanticRun = semantic_run(project_dir=tmp_path / "orders", files=test_case.files)

    assert run.returncode == 1
    assert diagnostic_codes(run.report) == test_case.expected_codes
    assert set(test_case.expected_notes) <= diagnostic_notes(run.report)


@pytest.mark.parametrize(
    "test_case",
    [
        NativeSemanticChecksCliTestCase(
            description="an unqualified group key only one source without columns reads",
            files=open_group_files(
                config=_CONFIG, select_list="s.carrier_code, COUNT(*) AS shipment_count"
            ),
            expected_codes=(),
            expected_notes=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_unqualified_group_key_of_sources_without_columns_when_compiling_then_it_passes(
    test_case: NativeSemanticChecksCliTestCase, tmp_path: Path
) -> None:
    run: SemanticRun = semantic_run(project_dir=tmp_path / "orders", files=test_case.files)

    assert (run.returncode, diagnostic_codes(run.report)) == (0, test_case.expected_codes)


@pytest.mark.parametrize(
    "test_case",
    [
        NativeSemanticChecksCliTestCase(
            description="a PostgreSQL GROUP BY position inside the result columns",
            files={
                "sqlbuild_project.toml": _POSTGRES_CONFIG,
                "sql/sources/raw.yml": _TYPED_ORDERS,
                "sql/models/order_totals.sql": (
                    'MODEL (description "Order totals");\n\n'
                    'SELECT order_id, SUM(amount) AS total FROM __source("raw_orders") GROUP BY 1\n'
                ),
            },
            expected_codes=(),
            expected_notes=(),
        ),
        NativeSemanticChecksCliTestCase(
            description="a PostgreSQL ORDER BY of an aggregate output an ungrouped input also names",
            files={
                "sqlbuild_project.toml": _POSTGRES_CONFIG,
                "sql/sources/raw.yml": _ORDER_STATUSES,
                "sql/models/customer_spend.sql": (
                    'MODEL (description "Spend per customer");\n\n'
                    'SELECT customer_id, SUM(amount) AS amount FROM __source("raw_orders")\n'
                    "GROUP BY customer_id ORDER BY amount\n"
                ),
            },
            expected_codes=(),
            expected_notes=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sql_the_dialect_accepts_when_compiling_then_no_dialect_rule_fires(
    test_case: NativeSemanticChecksCliTestCase, tmp_path: Path
) -> None:
    run: SemanticRun = semantic_run(project_dir=tmp_path / "orders", files=test_case.files)

    assert (run.returncode, diagnostic_codes(run.report)) == (0, test_case.expected_codes)


@pytest.mark.parametrize(
    "test_case",
    [
        SemanticHelpCliTestCase(
            description="a PostgreSQL ORDER BY name two select items output",
            files={
                "sqlbuild_project.toml": _POSTGRES_CONFIG,
                "sql/sources/raw.yml": _ORDER_STATUSES,
                "sql/models/status_codes.sql": (
                    'MODEL (description "Statuses with their customers");\n\n'
                    "SELECT status, customer_id AS status, COUNT(*) AS order_count\n"
                    'FROM __source("raw_orders") GROUP BY 1, 2 ORDER BY status\n'
                ),
            },
            expected_diagnostics=(
                (
                    "B003",
                    "give each select item a distinct name, or refer to the intended one by its "
                    "expression, its position or, for a column, its input alias",
                ),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_select_items_sharing_an_ordered_name_when_compiling_then_help_names_the_clash(
    test_case: SemanticHelpCliTestCase, tmp_path: Path
) -> None:
    run: SemanticRun = semantic_run(project_dir=tmp_path / "orders", files=test_case.files)

    assert (run.returncode, diagnostic_helps(run.report)) == (1, test_case.expected_diagnostics)


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
