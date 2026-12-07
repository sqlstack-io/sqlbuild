"""E2E coverage of Snowflake SQL that SQLBabel converts for a local scenario run."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.scenario._test_types import (
    SnowflakeConversionScenarioTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.scenario.helpers import (
    build_offline_snowflake_project_toml,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_WORD_BOUNDARY_FILES: dict[str, str] = {
    "sqlbuild_project.toml": build_offline_snowflake_project_toml(),
    "sql/sources/raw.yml": (
        "sources:\n  - name: raw_notes\n    description: Support notes.\n"
        "    schema: main\n    table: raw_notes\n    columns:\n"
        '      - {name: note_id, type: "NUMBER(38,0)"}\n'
        "      - {name: body, type: VARCHAR}\n"
    ),
    "sql/models/refund_notes.sql": (
        'MODEL (description "Whether each note mentions a refund as a whole word.");\n'
        r"SELECT note_id, REGEXP_LIKE(body, '.*\\brefund\\b.*', 'i') AS mentions_refund"
        "\n"
        'FROM __source("raw_notes")\n'
    ),
    "tests/scenarios/refund_notes__word_boundary.sql": (
        "SCENARIO (description 'A word boundary in REGEXP_LIKE replays locally.');\n"
        "WITH\n"
        "__source__raw_notes AS (\n"
        "  SELECT 1 AS note_id, 'Asked for a refund.' AS body\n"
        "  UNION ALL SELECT 2, 'Refunded already'\n"
        "  UNION ALL SELECT 3, 'refund_id 42'\n"
        "),\n"
        "__expected__refund_notes AS (\n"
        "  SELECT 1 AS note_id, TRUE AS mentions_refund\n"
        "  UNION ALL SELECT 2, FALSE\n"
        "  UNION ALL SELECT 3, FALSE\n"
        ")\n"
        "SELECT 1\n"
    ),
}

# The sources declare no types, so the compiler leaves the text = NUMBER key to SQLBabel, which
# reads the types from the fixtures. The row counts give the plan DuckDB failed on when the key
# was guarded: a LEFT nested-loop join over a RIGHT hash join that keeps a text dictionary.
_TEXT_NUMBER_JOIN_FILES: dict[str, str] = {
    "sqlbuild_project.toml": build_offline_snowflake_project_toml(),
    "sql/sources/raw.yml": (
        "sources:\n"
        "  - name: raw_days\n    description: Calendar days.\n"
        "    schema: main\n    table: raw_days\n"
        "    columns:\n      - {name: day_id}\n      - {name: day_name}\n"
        "  - name: raw_stock\n    description: Stock counts.\n"
        "    schema: main\n    table: raw_stock\n"
        "    columns:\n      - {name: day_id}\n      - {name: product_id}\n"
        "      - {name: product_code}\n"
        "  - name: raw_sales\n    description: Sales.\n"
        "    schema: main\n    table: raw_sales\n"
        "    columns:\n      - {name: product_id}\n      - {name: day_id}\n"
        "      - {name: quantity}\n"
        "  - name: raw_returns\n    description: Returns.\n"
        "    schema: main\n    table: raw_returns\n"
        "    columns:\n      - {name: product_id}\n      - {name: day_id}\n"
    ),
    "sql/models/stock_returns.sql": (
        'MODEL (description "Stock days with their sales, matched to returns by product code.");\n'
        "SELECT d.day_name, s.quantity\n"
        'FROM __source("raw_stock") AS k\n'
        'JOIN __source("raw_days") AS d ON k.day_id = d.day_id\n'
        'LEFT JOIN __source("raw_sales") AS s\n'
        "  ON k.product_id = s.product_id AND s.day_id = k.day_id\n"
        'LEFT JOIN __source("raw_returns") AS r ON k.product_code = r.product_id\n'
        "ORDER BY 1, 2\n"
        "LIMIT 2\n"
    ),
    "tests/scenarios/stock_returns__text_key.sql": (
        "SCENARIO (description 'A text product code joins a NUMBER product id locally.');\n"
        "WITH\n"
        "__source__raw_days AS (\n"
        "  SELECT SEQ4()::NUMBER(38,0) AS day_id, 'day_' || SEQ4() AS day_name\n"
        "  FROM TABLE(GENERATOR(ROWCOUNT => 400))\n"
        "),\n"
        "__source__raw_stock AS (\n"
        "  SELECT (SEQ4() % 400)::NUMBER(38,0) AS day_id,\n"
        "    (SEQ4() % 1000)::NUMBER(38,0) AS product_id,\n"
        "    (SEQ4() % 1000)::VARCHAR AS product_code\n"
        "  FROM TABLE(GENERATOR(ROWCOUNT => 3000))\n"
        "),\n"
        "__source__raw_sales AS (\n"
        "  SELECT (SEQ4() % 1000)::NUMBER(38,0) AS product_id,\n"
        "    (SEQ4() % 400)::NUMBER(38,0) AS day_id, (SEQ4() % 50)::NUMBER(38,0) AS quantity\n"
        "  FROM TABLE(GENERATOR(ROWCOUNT => 10000))\n"
        "),\n"
        "__source__raw_returns AS (\n"
        "  SELECT (SEQ4() % 1000)::NUMBER(38,0) AS product_id,\n"
        "    ((SEQ4() * 7) % 400)::NUMBER(38,0) AS day_id\n"
        "  FROM TABLE(GENERATOR(ROWCOUNT => 1500))\n"
        "),\n"
        "__expected__stock_returns AS (\n"
        "  SELECT 'day_0' AS day_name, 0 AS quantity UNION ALL SELECT 'day_0', 0\n"
        ")\n"
        "SELECT 1\n"
    ),
}


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeConversionScenarioTestCase(
            description="a word boundary in a REGEXP_LIKE pattern",
            project_files=_WORD_BOUNDARY_FILES,
            scenario_name="refund_notes__word_boundary",
            expected_stdout_fragment="PASS=1  FAIL=0  TOTAL=1",
        ),
        SnowflakeConversionScenarioTestCase(
            description="a text column joined to a NUMBER column",
            project_files=_TEXT_NUMBER_JOIN_FILES,
            scenario_name="stock_returns__text_key",
            expected_stdout_fragment="PASS=1  FAIL=0  TOTAL=1",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_sql_sqlbabel_converts_when_replaying_locally_then_the_scenario_passes(
    test_case: SnowflakeConversionScenarioTestCase, tmp_path: Path
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="snowflake_conversions", repo_files=test_case.project_files
    )

    replayed: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "scenario", "test", "--run-on", "local", test_case.scenario_name),
        project_dir=project_dir,
    )

    assert replayed.returncode == 0, replayed.stdout + replayed.stderr
    assert test_case.expected_stdout_fragment in replayed.stdout, replayed.stdout


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])
