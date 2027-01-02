"""E2E coverage of dialect syntax that compile analysis parses, types and expands."""

from __future__ import annotations

import json
import shutil
from pathlib import Path
from typing import Any

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    DialectSyntaxCompileE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import (
    compile_dialect_syntax_project,
    dialect_syntax_model,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import REPO_ROOT, run_sqb

_PARSER_VERDICTS: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/parser_verdicts"


@pytest.mark.parametrize(
    "test_case",
    [
        DialectSyntaxCompileE2ETestCase(
            description="stars over derived tables expand to their columns",
            adapter="duckdb",
            models={
                "unaliased": dialect_syntax_model(
                    "Unaliased.", "SELECT * FROM (SELECT 1 AS order_id, 'a' AS status)"
                ),
                "set_operation": dialect_syntax_model(
                    "Set operation.",
                    "SELECT * FROM (SELECT 1 AS order_id UNION ALL SELECT 2) AS s",
                ),
                "renamed": dialect_syntax_model(
                    "Renamed.", "SELECT * FROM (SELECT 1 AS order_id, 'a' AS status) AS s(a, b)"
                ),
            },
            expected_exit_code=0,
            expected_codes=(),
            expected_column_counts={"unaliased": 2, "set_operation": 1, "renamed": 2},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="star EXCLUDE drops a column before set operation arms are compared",
            adapter="duckdb",
            models={
                "orders": dialect_syntax_model(
                    "Orders.",
                    "SELECT * EXCLUDE (status) FROM (SELECT 1 AS order_id, 'a' AS status) AS t "
                    "UNION ALL SELECT 2 AS order_id",
                ),
            },
            expected_exit_code=0,
            expected_codes=(),
            expected_column_counts={"orders": 1},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="column alias lists name table function and table columns",
            adapter="duckdb",
            models={
                "series": dialect_syntax_model(
                    "Series.", "SELECT g.n FROM generate_series(1, 3) AS g(n)"
                ),
                "orders": dialect_syntax_model("Orders.", "SELECT 1 AS id, 'a' AS items"),
                "renamed_orders": dialect_syntax_model(
                    "Renamed orders.", 'SELECT o.a, o.b FROM __ref("orders") AS o(a, b)'
                ),
            },
            expected_exit_code=0,
            expected_codes=(),
            expected_column_counts={"series": 1, "renamed_orders": 2},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="DuckDB windows, comma-joined LATERAL and grouped lambdas bind",
            adapter="duckdb",
            models={
                "orders": dialect_syntax_model(
                    "Orders.", "SELECT 1 AS order_id, 'g' AS grp, 10 AS amount, [1, 2] AS items"
                ),
                "neighbours": dialect_syntax_model(
                    "Neighbours.",
                    "SELECT o.order_id, LAG(o.amount) OVER (ORDER BY o.order_id) AS prev_1, "
                    "LAG(o.amount, 2) OVER (ORDER BY o.order_id) AS prev_2, "
                    "LEAD(o.amount, 1, 0) OVER (ORDER BY o.order_id) AS next_1 "
                    'FROM __ref("orders") AS o',
                ),
                "items": dialect_syntax_model(
                    "Items.",
                    'SELECT o.order_id, u.item FROM __ref("orders") AS o, '
                    "LATERAL (SELECT x.item FROM (SELECT UNNEST(o.items) AS item) AS x) AS u",
                ),
                "groups": dialect_syntax_model(
                    "Groups.",
                    "SELECT o.grp, list_filter(list(o.amount), lambda e: e > 1) AS big_amounts "
                    'FROM __ref("orders") AS o GROUP BY o.grp',
                ),
            },
            expected_exit_code=0,
            expected_codes=(),
            expected_column_counts={"neighbours": 4, "items": 2, "groups": 2},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="DuckDB JSON and AT TIME ZONE outputs prove their contract types",
            adapter="duckdb",
            models={
                "orders": dialect_syntax_model(
                    "Orders.",
                    "SELECT 1 AS order_id, 10 AS amount, "
                    "TIMESTAMPTZ '2024-01-01 00:00:00+00' AS placed_at",
                ),
                "documents": dialect_syntax_model(
                    "Documents.",
                    "SELECT o.order_id, CAST('{\"a\": 1}' AS JSON) AS doc, "
                    "to_json(o.amount) AS amount_json, "
                    "o.placed_at AT TIME ZONE 'UTC' AS placed_at_utc "
                    'FROM __ref("orders") AS o',
                    ", contract enforced, columns (order_id (type INTEGER), doc (type JSON), "
                    "amount_json (type JSON), placed_at_utc (type TIMESTAMP))",
                ),
            },
            expected_exit_code=0,
            expected_codes=(),
            expected_column_counts={"documents": 4},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="Snowflake typed lambdas and subscripts before a colon path parse",
            adapter="snowflake",
            models={
                "totals": dialect_syntax_model(
                    "Totals.",
                    "SELECT REDUCE(ARRAY_CONSTRUCT(1, 2), 0::DOUBLE, "
                    "(total DOUBLE, item VARIANT) -> total + item::DOUBLE) AS total",
                ),
                "names": dialect_syntax_model(
                    "Names.",
                    "SELECT o.f[0]:name::VARCHAR AS name "
                    "FROM (SELECT PARSE_JSON('[{\"name\": 1}]') AS f) AS o",
                ),
            },
            expected_exit_code=0,
            expected_codes=(),
            expected_column_counts={"totals": 1, "names": 1},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="Snowflake rejects Oracle's CONNECT_BY_ISLEAF pseudo-column",
            adapter="snowflake",
            models={
                "tree": dialect_syntax_model(
                    "Tree.",
                    "SELECT e.id, CONNECT_BY_ISLEAF AS leaf, LEVEL AS depth "
                    "FROM (SELECT 1 AS id, NULL AS parent_id) AS e "
                    "START WITH e.parent_id IS NULL CONNECT BY PRIOR e.id = e.parent_id",
                ),
            },
            expected_exit_code=1,
            expected_codes=("B002",),
            expected_column_counts={},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="Snowflake accepts VALUES in FROM inside a CTE",
            adapter="snowflake",
            models={
                "codes": dialect_syntax_model(
                    "Codes.",
                    "WITH v AS (SELECT t.code FROM (VALUES (1), (2)) AS t(code)) "
                    "SELECT v.code FROM v",
                ),
            },
            expected_exit_code=0,
            expected_codes=(),
            expected_column_counts={"codes": 1},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="a ClickHouse DATE_TRUNC timestamp cursor keeps its timestamp type",
            adapter="clickhouse",
            models={
                "events": dialect_syntax_model("Events.", "SELECT CAST(now() AS DateTime) AS ts"),
                "hourly_events": dialect_syntax_model(
                    "Hourly events.",
                    "SELECT DATE_TRUNC('hour', e.ts) AS hour_ts FROM __ref(\"events\") AS e",
                    ", materialized incremental, incremental_strategy append, cursor hour_ts, "
                    "cursor_type timestamp, cursor_grain hour",
                ),
            },
            expected_exit_code=0,
            expected_codes=(),
            expected_column_counts={"hourly_events": 1},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="BigQuery RANGE types parse in casts",
            adapter="bigquery",
            models={
                "periods": dialect_syntax_model(
                    "Periods.",
                    "SELECT CAST(NULL AS RANGE<DATE>) AS period, "
                    "CAST(NULL AS RANGE<TIMESTAMP>) AS active_window",
                ),
            },
            expected_exit_code=0,
            expected_codes=(),
            expected_column_counts={"periods": 2},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_dialect_syntax_when_compiling_then_analysis_parses_and_types_it(
    test_case: DialectSyntaxCompileE2ETestCase, tmp_path: Path
) -> None:
    compiled, codes, column_counts = compile_dialect_syntax_project(test_case, tmp_path)

    assert compiled.returncode == test_case.expected_exit_code, compiled.stdout + compiled.stderr
    assert codes == test_case.expected_codes
    assert {
        name: column_counts[name] for name in test_case.expected_column_counts
    } == test_case.expected_column_counts, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        DialectSyntaxCompileE2ETestCase(
            description="Snowflake rejects a CTE whose body is a bare VALUES list",
            adapter="snowflake",
            models={
                "codes": dialect_syntax_model(
                    "Codes.", "WITH v AS (VALUES (1), (2)) SELECT v.column1 AS code FROM v"
                ),
            },
            expected_exit_code=1,
            expected_codes=("P001",),
            expected_column_counts={},
            selected_rules=("SQLCLEAN001",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_syntax_error_when_compiling_then_compile_fails_with_an_error(
    test_case: DialectSyntaxCompileE2ETestCase, tmp_path: Path
) -> None:
    compiled, codes, _ = compile_dialect_syntax_project(test_case, tmp_path)

    assert compiled.returncode == test_case.expected_exit_code, compiled.stdout + compiled.stderr
    assert codes, compiled.stdout + compiled.stderr


def _nested(depth: int) -> str:
    """A query whose one value sits inside `depth` pairs of parentheses."""

    return f"SELECT {'(' * depth}1{')' * depth} AS x"


@pytest.mark.parametrize(
    "test_case",
    [
        DialectSyntaxCompileE2ETestCase(
            description="DuckDB runs nesting deeper than its parser's guard",
            adapter="duckdb",
            models={"deep": dialect_syntax_model("Deep.", _nested(250))},
            expected_exit_code=0,
            expected_codes=("P026",),
            expected_column_counts={},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="BigQuery nesting past its parser's guard is no syntax verdict",
            adapter="bigquery",
            models={"deep": dialect_syntax_model("Deep.", _nested(700))},
            expected_exit_code=0,
            expected_codes=("P026",),
            expected_column_counts={},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="Snowflake nesting past its parser's guard is no syntax verdict",
            adapter="snowflake",
            models={"deep": dialect_syntax_model("Deep.", _nested(700))},
            expected_exit_code=0,
            expected_codes=("P026",),
            expected_column_counts={},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="ClickHouse WITH TOTALS without GROUP BY is a parser gap",
            adapter="clickhouse",
            models={
                "totals": dialect_syntax_model(
                    "Totals.", "SELECT count() AS n FROM numbers(3) WITH TOTALS"
                )
            },
            expected_exit_code=0,
            expected_codes=("P026",),
            expected_column_counts={},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="ClickHouse star EXCEPT with a pattern is a parser gap",
            adapter="clickhouse",
            models={
                "kept": dialect_syntax_model(
                    "Kept.", "SELECT * EXCEPT('^b') FROM (SELECT 1 AS a, 2 AS b)"
                )
            },
            expected_exit_code=0,
            expected_codes=("P026",),
            expected_column_counts={},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="SQL Server GROUP BY WITH ROLLUP is a parser gap",
            adapter="sqlserver",
            models={
                "rollup": dialect_syntax_model(
                    "Rollup.",
                    "SELECT o.grp, COUNT(*) AS n FROM (SELECT 'a' AS grp) AS o "
                    "GROUP BY o.grp WITH ROLLUP",
                )
            },
            expected_exit_code=0,
            expected_codes=("P026",),
            expected_column_counts={},
        ),
        DialectSyntaxCompileE2ETestCase(
            description="SQL Server bit shift operators are a parser gap",
            adapter="sqlserver",
            models={"shifted": dialect_syntax_model("Shifted.", "SELECT 1 << 2 AS x")},
            expected_exit_code=0,
            expected_codes=("P026",),
            expected_column_counts={},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sql_the_parser_declines_without_a_syntax_verdict_when_compiling_then_it_only_warns(
    test_case: DialectSyntaxCompileE2ETestCase, tmp_path: Path
) -> None:
    compiled, codes, _ = compile_dialect_syntax_project(test_case, tmp_path)

    assert compiled.returncode == test_case.expected_exit_code, compiled.stdout + compiled.stderr
    assert codes == test_case.expected_codes


_MISPLACED_AND: str = "SELECT t.x AS id\nFROM (SELECT 1 AS x) AS t\nWHERE AND t.x = 1"


def _syntax_error_case(
    adapter: str, sql: str, expected_message_part: str
) -> DialectSyntaxCompileE2ETestCase:
    return DialectSyntaxCompileE2ETestCase(
        description=f"{adapter}: {expected_message_part}",
        adapter=adapter,
        models={"orders": dialect_syntax_model("Orders.", sql)},
        expected_exit_code=1,
        expected_codes=("P001",),
        expected_column_counts={},
        expected_message_part=expected_message_part,
    )


@pytest.mark.parametrize(
    "test_case",
    [
        _syntax_error_case(
            "duckdb", _MISPLACED_AND, "orders.sql:4:7): the duckdb parser stops at `AND`"
        ),
        _syntax_error_case(
            "postgres", _MISPLACED_AND, "orders.sql:4:7): the postgres parser stops at `AND`"
        ),
        _syntax_error_case(
            "bigquery", _MISPLACED_AND, "orders.sql:4:7): the bigquery parser stops at `AND`"
        ),
        _syntax_error_case(
            "sqlserver", _MISPLACED_AND, "orders.sql:4:7): the tsql parser stops at `AND`"
        ),
        _syntax_error_case(
            "clickhouse", _MISPLACED_AND, "orders.sql:4:11): the clickhouse parser stops at `t`"
        ),
        _syntax_error_case(
            "sqlserver",
            "SELECT t.x AS id,\n  LENGTH(t.x) AS n\nFROM (SELECT 'a' AS x) AS t",
            "orders.sql:3:9): the tsql parser stops at `(`: not a recognized built-in function name",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sql_the_parser_reports_as_invalid_when_compiling_then_p001_places_the_token(
    test_case: DialectSyntaxCompileE2ETestCase, tmp_path: Path
) -> None:
    compiled, codes, _ = compile_dialect_syntax_project(test_case, tmp_path)

    assert compiled.returncode == test_case.expected_exit_code, compiled.stdout + compiled.stderr
    assert codes == test_case.expected_codes
    assert test_case.expected_message_part in compiled.stdout, compiled.stdout


@pytest.mark.parametrize("case", ["syntax_error", "parser_gap"])
def test_given_duckshop_parser_verdicts_when_compiling_then_only_invalid_sql_fails(
    case: str, tmp_path: Path
) -> None:
    fixture: Path = _PARSER_VERDICTS / case
    _ = shutil.copytree(fixture, tmp_path, dirs_exist_ok=True)
    expected: dict[str, Any] = json.loads(
        (fixture / "expected_diagnostics.json").read_text(encoding="utf-8")
    )

    compiled = run_sqb(command=("--no-color", "compile", "--json"), project_dir=tmp_path)

    diagnostics: list[dict[str, str]] = json.loads(compiled.stdout)["diagnostics"]
    assert compiled.returncode == expected["exit_code"], compiled.stdout + compiled.stderr
    assert [
        (item["code"], item["severity"], message_part in item["message"])
        for item, (_, _, message_part) in zip(diagnostics, expected["diagnostics"], strict=True)
    ] == [(code, severity, True) for code, severity, _ in expected["diagnostics"]], compiled.stdout


@pytest.mark.xfail(
    strict=True,
    reason="Native Snowflake parse errors carry no syntax flag, so a bare VALUES CTE reports P026",
)
@pytest.mark.parametrize(
    "test_case",
    [
        DialectSyntaxCompileE2ETestCase(
            description="Snowflake rejects a CTE whose body is a bare VALUES list",
            adapter="snowflake",
            models={
                "codes": dialect_syntax_model(
                    "Codes.", "WITH v AS (VALUES (1), (2)) SELECT v.column1 AS code FROM v"
                ),
            },
            expected_exit_code=1,
            expected_codes=("P001",),
            expected_column_counts={},
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_syntax_error_when_compiling_then_it_is_reported_as_p001(
    test_case: DialectSyntaxCompileE2ETestCase, tmp_path: Path
) -> None:
    _, codes, _ = compile_dialect_syntax_project(test_case, tmp_path)

    assert codes == test_case.expected_codes
