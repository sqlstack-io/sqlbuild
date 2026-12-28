"""`sqb test --run-on`: unit tests run locally in DuckDB when SQLBabel converts them."""

import json
import os
import re
from importlib.metadata import version
from pathlib import Path
from subprocess import CompletedProcess

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.scenario.helpers import (
    build_scenario_project_files,
)
from tests.e2e.src.sqlbuild.cli.commands.main.test._test_types import (
    ConvertedStatementE2ETestCase,
    LocalPlacementE2ETestCase,
    LocalPythonUdfE2ETestCase,
    LocalTestInputsE2ETestCase,
    RefusalReportE2ETestCase,
    RunOnFallbackProgressE2ETestCase,
    RunOnLocalJsonE2ETestCase,
    RunOnPrecedenceE2ETestCase,
    RunOnTextE2ETestCase,
    ScenarioRunOnFlagsE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.test.helpers import (
    EVENT_FILES,
    GUARDED_FILES,
    LOCAL_PYTHON,
    SNOWFLAKE_FILES,
    UNMOCKED_SOURCE_FILES,
    check_placements,
    python_udf_files,
    refusal_places,
    refused_tests,
    run_on_counts,
    run_on_precedence_files,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    prepare_waffle_shop,
    run_sqb,
)

_DURATION: re.Pattern[str] = re.compile(r"  \d+\.\d+s$", re.MULTILINE)
_DUCKDB: str = version("duckdb")
_UNVERSIONED_PACKAGE: tuple[tuple[str, str], ...] = (
    (
        "sqlbuild_unversioned-0.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: sqlbuild_unversioned\n",
    ),
)
# Installed as `sitecustomize`, so the CLI runs as on an install without numpy.
_WITHOUT_NUMPY: tuple[tuple[str, str], ...] = (
    ("sitecustomize.py", 'import sys\n\nsys.modules["numpy"] = None\n'),
)
# A project with no warehouse connection, as on a CI runner without credentials.
_NO_CONNECTION: tuple[tuple[str, str], ...] = (
    (
        "sqlbuild_project.toml",
        'name = "orders"\nadapter = "snowflake"\ndefault_target = "dev"\n\n'
        '[defaults]\ndatabase = "ANALYTICS"\n\n[targets.dev]\nschema = "dev"\n',
    ),
)
_PROJECTS: dict[str, dict[str, str]] = {"snowflake": SNOWFLAKE_FILES}
# Nine tests of one model, each converting its own SQL, so SQLBabel runs in worker processes; the
# installed `sitecustomize` makes SQLBabel panic, as a Rust panic reaches Python, on the fifth.
_PANICKED_STATUS: str = "panicked_status"
_NINE_TESTS: dict[str, str] = {
    "sqlbuild_project.toml": _NO_CONNECTION[0][1],
    "sql/sources/raw_orders.yml": SNOWFLAKE_FILES["sql/sources/raw_orders.yml"],
    "sql/models/marts/order_status.sql": SNOWFLAKE_FILES["sql/models/marts/order_status.sql"],
    **{
        f"tests/unit/test_order_status_{number}.sql": (
            "TEST();\n\nWITH\n"
            f"__source__raw_orders AS (SELECT {number} AS order_id, "
            f"'{_PANICKED_STATUS if number == 5 else f'status_{number}'}' AS status),\n"
            f"__expected__order_status AS (SELECT {number} AS order_id, 0 AS is_completed)\n"
            "SELECT 1\n"
        )
        for number in range(1, 10)
    },
}
_SQLBABEL_PANICS: str = f"""import sqlbabel

PanicException = type("PanicException", (BaseException,), {{"__module__": "pyo3_runtime"}})
_convert = sqlbabel.convert


def _panicking(*, sql, **kwargs):
    if "{_PANICKED_STATUS}" in sql:
        raise PanicException("start byte index 4 is not a char boundary")
    return _convert(sql=sql, **kwargs)


sqlbabel.convert = _panicking
"""
# A scalar subquery beside a step over a VARIANT, whose check once sliced the converted SQL inside
# a multi-byte step marker and stopped the whole run.
_SUBQUERY_BESIDE_VARIANT_STEP: dict[str, str] = {
    "sqlbuild_project.toml": _NO_CONNECTION[0][1],
    "sql/sources/raw_orders.yml": (
        "sources:\n"
        "  - name: raw_orders\n    description: Raw orders.\n"
        "    database: RAW\n    schema: shop\n    table: orders\n"
        "    columns:\n"
        "      - name: order_id\n        type: NUMBER(38,0)\n"
        "      - name: items\n        type: VARIANT\n"
    ),
    "sql/models/order_scores.sql": (
        "MODEL (description 'Each order scored by its item count and the newest order id.');\n\n"
        "SELECT\n"
        "  order_id,\n"
        '  ARRAY_SIZE(items) + (SELECT MAX(order_id) FROM __source("raw_orders")) AS score\n'
        'FROM __source("raw_orders")\n'
    ),
    "tests/unit/test_order_scores.sql": (
        "TEST();\n\nWITH\n"
        "__source__raw_orders AS (\n"
        "  SELECT 1 AS order_id, PARSE_JSON('[1, 2]') AS items\n"
        "  UNION ALL SELECT 3 AS order_id, PARSE_JSON('[]') AS items\n"
        "),\n"
        "__expected__order_scores AS (\n"
        "  SELECT 1 AS order_id, 5 AS score UNION ALL SELECT 3 AS order_id, 3 AS score\n"
        ")\n"
        "SELECT 1\n"
    ),
}
# A timestamp whose offset holds a multibyte character, whose conversion once split the character
# and stopped the whole run.
_MULTIBYTE_TIMESTAMP_OFFSET: dict[str, str] = {
    "sqlbuild_project.toml": _NO_CONNECTION[0][1],
    "sql/sources/raw_orders.yml": (
        "sources:\n"
        "  - name: raw_orders\n    description: Raw orders.\n"
        "    database: RAW\n    schema: shop\n    table: orders\n"
        "    columns:\n"
        "      - name: order_id\n        type: NUMBER(38,0)\n"
    ),
    "sql/models/order_times.sql": (
        "MODEL (description 'Each order with a fixed timestamp.');\n\n"
        "SELECT\n"
        "  order_id,\n"
        "  '2020-01-01 00:00:00 +\U0001f600'::TIMESTAMP_TZ AS placed_at\n"
        'FROM __source("raw_orders")\n'
    ),
    "tests/unit/test_order_times.sql": (
        "TEST();\n\nWITH\n"
        "__source__raw_orders AS (SELECT 1 AS order_id),\n"
        "__expected__order_times AS (SELECT 1 AS order_id, NULL::TIMESTAMP_TZ AS placed_at)\n"
        "SELECT 1\n"
    ),
}
_ALLOW_HASH: str = "\n[testing.local]\nallow = { hash = true }\n"
# A scenario's NOT IN over a seed column declared NOT NULL: the declaration is no proof that the
# loaded rows hold no NULL, so the scenario needs `not_in_nullable` allowed to run locally.
_NOT_IN_DECLARED: dict[str, str] = {
    "sql/seeds/cancelled_orders.csv": "order_id\n2\n",
    "sql/seeds/cancelled_orders.yml": (
        "seeds:\n  - name: cancelled_orders\n    description: Cancelled orders.\n    columns:\n"
        "      - name: order_id\n        type: NUMBER(38,0)\n        nullable: false\n"
    ),
    "sql/models/marts/order_openness.sql": (
        "MODEL (description 'Whether each order is still open.');\n\n"
        "SELECT\n"
        "  order_id,\n"
        '  order_id NOT IN (SELECT order_id FROM __seed("cancelled_orders")) AS is_open\n'
        'FROM __source("raw_orders")\n'
    ),
    "tests/scenarios/order_openness__cancelled.sql": (
        "SCENARIO (description 'A cancelled order is not open.');\n\nWITH\n"
        "__source__raw_orders AS (\n"
        "  SELECT 1 AS order_id, 'completed' AS status\n"
        "  UNION ALL SELECT 2 AS order_id, 'cancelled' AS status\n"
        "),\n"
        "__expected__order_openness AS (\n"
        "  SELECT 1 AS order_id, TRUE AS is_open\n"
        "  UNION ALL SELECT 2 AS order_id, FALSE AS is_open\n"
        ")\n"
        "SELECT 1\n"
    ),
}
# CHECK_XML runs in DuckDB through SQLBabel's own Python function, not a project function.
_XML_CHECK: dict[str, str] = {
    "sql/sources/raw_notes.yml": (
        "sources:\n  - name: raw_notes\n    description: Raw order notes.\n"
        "    database: RAW\n    schema: shop\n    table: notes\n"
        "    columns:\n"
        "      - name: order_id\n        type: NUMBER(38,0)\n"
        "      - name: note\n        type: VARCHAR\n"
    ),
    "sql/models/marts/note_checks.sql": (
        "MODEL (description 'Whether each order note is well-formed XML.');\n\n"
        'SELECT order_id, CHECK_XML(note) IS NULL AS is_xml\nFROM __source("raw_notes")\n'
    ),
    "tests/unit/test_note_checks.sql": (
        "TEST();\n\nWITH\n"
        "__source__raw_notes AS (\n"
        "  SELECT 1 AS order_id, '<note>gift</note>' AS note\n"
        "  UNION ALL SELECT 2 AS order_id, '<note>gift' AS note\n"
        "),\n"
        "__expected__note_checks AS (\n"
        "  SELECT 1 AS order_id, TRUE AS is_xml\n"
        "  UNION ALL SELECT 2 AS order_id, FALSE AS is_xml\n"
        ")\n"
        "SELECT 1\n"
    ),
    "tests/scenarios/note_checks__xml.sql": (
        "SCENARIO (description 'Only well-formed notes are XML.');\n\nWITH\n"
        "__source__raw_notes AS (SELECT 1 AS order_id, '<note>gift</note>' AS note),\n"
        "__expected__note_checks AS (SELECT 1 AS order_id, TRUE AS is_xml)\n"
        "SELECT 1\n"
    ),
}
_HASH_OVERRIDE: str = (
    "FUNCTION (\n  arguments (x VARCHAR),\n  returns NUMBER(19,0),\n  replaces HASH,\n"
    "  dialect duckdb\n);\nhash(x)\n"
)


# SQL functions a local test runs as the DuckDB macros SQLBabel converts their bodies into: a scalar,
# one calling it twice, and a table function. `account_tag`'s body is a Snowflake call with no
# DuckDB counterpart, so a test calling it needs the warehouse.
_SQL_FUNCTIONS: dict[str, str] = {
    "sqlbuild_project.toml": _NO_CONNECTION[0][1],
    "sql/sources/raw_orders.yml": (
        "sources:\n"
        "  - name: raw_orders\n    description: Raw orders.\n"
        "    database: RAW\n    schema: shop\n    table: orders\n"
        "    columns:\n"
        "      - name: order_id\n        type: NUMBER(38,0)\n"
        "      - name: qty\n        type: NUMBER(38,0)\n"
    ),
    "sql/functions/sql/add_one.sql": (
        'FUNCTION (\n  description "One more than a quantity",\n'
        "  arguments (qty INTEGER),\n  returns INTEGER,\n);\n\nqty + 1\n"
    ),
    "sql/functions/sql/add_two.sql": (
        'FUNCTION (\n  description "Two more than a quantity, through add_one",\n'
        "  arguments (qty INTEGER),\n  returns INTEGER,\n);\n\n"
        '__udf("add_one")(__udf("add_one")(qty))\n'
    ),
    "sql/functions/sql/evens.sql": (
        'FUNCTION (\n  description "A quantity and the one two above it",\n'
        "  arguments (first INTEGER),\n  returns table (k INTEGER)\n);\n\n"
        "SELECT first AS k UNION ALL SELECT first + 2 AS k\n"
    ),
    "sql/functions/sql/account_tag.sql": (
        'FUNCTION (\n  description "The account a quantity was counted in",\n'
        "  arguments (qty INTEGER),\n  returns VARCHAR,\n);\n\nCURRENT_ACCOUNT()\n"
    ),
    "sql/functions/python/shout.py": python_udf_files(packages="[]")[
        "sql/functions/python/shout.py"
    ],
    "sql/functions/sql/wrap.sql": (
        'FUNCTION (\n  description "A name, shouted through shout",\n'
        "  arguments (text VARCHAR),\n  returns VARCHAR,\n);\n\n"
        '__udf("shout")(text)\n'
    ),
    "sql/functions/sql/raw_order_ids.sql": (
        'FUNCTION (\n  description "Raw order ids from one on, named without __source",\n'
        "  arguments (first INTEGER),\n  returns table (order_id INTEGER)\n);\n\n"
        "SELECT o.order_id FROM RAW.shop.orders AS o WHERE o.order_id >= first\n"
    ),
    "sql/models/order_quantities.sql": (
        "MODEL (description 'Each order quantity, two higher.');\n\n"
        'SELECT order_id, __udf("add_two")(qty) AS qty_plus_two\nFROM __source("raw_orders")\n'
    ),
    "sql/models/order_accounts.sql": (
        "MODEL (description 'Each order with its account.');\n\n"
        'SELECT order_id, __udf("account_tag")(qty) AS tag\nFROM __source("raw_orders")\n'
    ),
    **{
        f"tests/unit/test_order_quantities_{name}.sql": (
            "TEST();\n\nWITH\n"
            "__source__raw_orders AS (SELECT 1 AS order_id, 5 AS qty),\n"
            f"__expected__order_quantities AS (SELECT 1 AS order_id, {qty} AS qty_plus_two)\n"
            "SELECT 1\n"
        )
        for name, qty in (("raised", 7), ("unraised", 5))
    },
    "tests/unit/test_even_quantities.sql": (
        'TEST (mode table_fn, name "even_quantities");\n\n'
        "WITH __table_fn_actual__ AS (\n"
        '  SELECT e.k FROM __table_fn("evens")(CAST(2 AS INTEGER)) AS e\n'
        "),\n"
        "__table_fn_expected__ AS (SELECT 2 AS k UNION ALL SELECT 4 AS k)\n"
    ),
    "tests/unit/test_wrap.sql": (
        'TEST (name "wrap_shouts");\n\n'
        "WITH __udf_actual__ AS (SELECT __udf(\"wrap\")('ada') AS loud),\n"
        "__udf_expected__ AS (SELECT 'ADA!' AS loud)\n"
    ),
    "tests/unit/test_raw_order_ids.sql": (
        'TEST (mode table_fn, name "raw_order_ids_from_one");\n\n'
        "WITH __table_fn_actual__ AS (\n"
        '  SELECT r.order_id FROM __table_fn("raw_order_ids")(CAST(1 AS INTEGER)) AS r\n'
        "),\n"
        "__table_fn_expected__ AS (SELECT CAST(NULL AS INTEGER) AS order_id WHERE FALSE)\n"
    ),
    "tests/unit/test_order_accounts.sql": (
        "TEST();\n\nWITH\n"
        "__source__raw_orders AS (SELECT 1 AS order_id, 5 AS qty),\n"
        "__expected__order_accounts AS (SELECT 1 AS order_id, 'example' AS tag)\nSELECT 1\n"
    ),
}


@pytest.mark.parametrize(
    "test_case",
    (
        RunOnLocalJsonE2ETestCase(
            description="waffle shop runs every test in DuckDB; the table function reads a table",
            project="waffle_shop",
            expected_exit_code=2,
            expected_placements={
                "returns_customer_orders": (
                    "error",
                    "local",
                    "project function: customer_orders",
                ),
                "test_fact_orders": ("pass", "local", None),
                "detects_completed_orders": ("pass", "local", None),
                "calculates_line_total_cents": ("pass", "local", None),
                "test_stg_orders": ("pass", "local", None),
            },
            expected_counts=(5, 0),
            expected_refusal_places=frozenset({("", "customer_orders", None, None)}),
            expected_refused_tests=("returns_customer_orders",),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_waffle_shop_when_testing_locally_then_unit_tests_run_in_duckdb_without_building(
    tmp_path: Path, test_case: RunOnLocalJsonE2ETestCase
) -> None:
    project: Path = prepare_waffle_shop(tmp_path)

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", "test", "--sql", "--run-on", "local", "--json"),
        project_dir=project,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    payload: dict[str, object] = json.loads(result.stdout)
    assert check_placements(payload["checks"]) == test_case.expected_placements  # type: ignore[arg-type]
    summary: dict[str, int] = payload["summary"]  # type: ignore[assignment]
    assert (summary["local_count"], summary["warehouse_count"]) == test_case.expected_counts
    assert refused_tests(payload["refusals"]) == list(test_case.expected_refused_tests)  # type: ignore[arg-type]
    assert "Statements:" not in result.stderr
    assert not (project / "waffle_shop.duckdb").exists()


@pytest.mark.parametrize(
    "test_case",
    (
        LocalPlacementE2ETestCase(
            description="open cursor end, assertion-only read, chained subset, ARRAY by JSON, generated-SQL refusal",
            files=EVENT_FILES,
            expected_checks={
                "test_events_window": ("pass", "local", None),
                "test_events_window_asserted": ("pass", "local", None),
                "test_event_ids": ("pass", "local", None),
                "test_event_time_lists": ("pass", "local", None),
                "test_event_times": (
                    "error",
                    "local",
                    "outside a rule's type conditions: node:union",
                ),
            },
            expected_refusals=(("node:union", "tests/unit/test_event_times.sql", None, True),),
            expected_text=(
                "SQLBuild problem: SQLBabel can't convert UNION",
                "--> tests/unit/test_event_times.sql\n",
            ),
            unexpected_text="target/run/tests",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_cursor_and_chained_tests_when_testing_locally_then_they_run_or_name_their_source(
    test_case: LocalPlacementE2ETestCase,
    tmp_path: Path,
) -> None:
    """Local runs keep the open end in range, compare listed columns and never name generated SQL."""

    project: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="run_on_events", repo_files=test_case.files
    )

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", "test", "--sql", "--run-on", "local", "--json"),
        project_dir=project,
    )
    text: CompletedProcess[str] = run_sqb(
        command=("--no-color", "test", "--sql", "--run-on", "local"), project_dir=project
    )

    assert result.returncode == 2, result.stdout + result.stderr
    payload: dict[str, object] = json.loads(result.stdout)
    assert check_placements(payload["checks"]) == test_case.expected_checks  # type: ignore[arg-type]
    refusals: list[dict[str, object]] = payload["refusals"]  # type: ignore[assignment]
    assert (
        tuple(
            (refusal["construct"], refusal["path"], refusal["line"], refusal["generated"])
            for refusal in refusals
        )
        == test_case.expected_refusals
    )
    for fragment in test_case.expected_text:
        assert fragment in text.stdout, text.stdout
    assert test_case.unexpected_text not in text.stdout, text.stdout


@pytest.mark.parametrize(
    "test_case",
    (
        RunOnPrecedenceE2ETestCase(
            description="DuckDB projects run locally by default",
            settings_toml="",
            target_line="",
            local_toml="",
            run_on_args=(),
            expected_counts=(1, 0),
        ),
        RunOnPrecedenceE2ETestCase(
            description="project settings choose the warehouse",
            settings_toml='\n[settings]\ntest_run_on = "warehouse"\n',
            target_line="",
            local_toml="",
            run_on_args=(),
            expected_counts=(0, 1),
        ),
        RunOnPrecedenceE2ETestCase(
            description="the local file's settings replace the project file's",
            settings_toml='\n[settings]\ntest_run_on = "warehouse"\n',
            target_line="",
            local_toml='[settings]\ntest_run_on = "local"\n',
            run_on_args=(),
            expected_counts=(1, 0),
        ),
        RunOnPrecedenceE2ETestCase(
            description="the target replaces settings",
            settings_toml='\n[settings]\ntest_run_on = "local"\n',
            target_line='test_run_on = "warehouse"\n',
            local_toml='[settings]\ntest_run_on = "local"\n',
            run_on_args=(),
            expected_counts=(0, 1),
        ),
        RunOnPrecedenceE2ETestCase(
            description="the flag replaces the target",
            settings_toml='\n[settings]\ntest_run_on = "warehouse"\n',
            target_line='test_run_on = "warehouse"\n',
            local_toml="",
            run_on_args=("--run-on", "local"),
            expected_counts=(1, 0),
        ),
        RunOnPrecedenceE2ETestCase(
            description="the local file's target replaces the project file's",
            settings_toml="",
            target_line='test_run_on = "warehouse"\n',
            local_toml='[targets.dev]\ntest_run_on = "local"\n',
            run_on_args=(),
            expected_counts=(1, 0),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_run_on_set_in_several_places_when_testing_then_flag_target_settings_win_in_order(
    tmp_path: Path, test_case: RunOnPrecedenceE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="run_on_precedence",
        repo_files=run_on_precedence_files(test_case),
    )

    counts: tuple[int, int] = run_on_counts(project=project, run_on_args=test_case.run_on_args)

    assert counts == test_case.expected_counts


@pytest.mark.parametrize(
    "test_case",
    (
        RunOnTextE2ETestCase(
            description="--verbose lists SQLBabel's refusals at the model and macro call",
            command=("test", "--sql", "--run-on", "local", "--verbose"),
            expected_exit_code=2,
            expected_text=(
                "   = help: allow it for local tests in sqlbuild_project.toml with\n"
                "           `[testing.local] allow = { hash = true }`;"
                " `sqlbabel explain hash` says when it is safe\n"
                "\n"
                "   1. @py.status_hash  macro, 1 test \u00b7 1 model\n"
                "       --> sql/models/staging/_sqlbuild/_macros/python/hashing.py:6:14\n"
                "        |\n"
                '      6 |     return f"HASH({column})"\n'
                "        |              ^^^^^^^^^^^^ DuckDB computes its own hash, never Snowflake's\n"
                "       = used by 1 model:\n"
                "         └── stg_order_flags  1 test   :5\n"
                "\n"
                "   2. stg_orders  1 test\n"
                "       --> sql/models/staging/stg_orders.sql:6:3\n"
            ),
        ),
        RunOnTextE2ETestCase(
            description="inspect names where each test runs and why",
            command=("test", "--sql", "--inspect"),
            expected_exit_code=0,
            expected_text=("test_order_status\n  runs on: local\n"),
        ),
        RunOnTextE2ETestCase(
            description="inspect gives the refusal as the warehouse reason",
            command=("test", "--sql", "--inspect"),
            expected_exit_code=0,
            expected_text=(
                "test_stg_orders\n"
                "  runs on: warehouse  (a known difference that isn't allowed: fn:HASH)\n"
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_snowflake_project_when_tests_need_conversion_then_reports_sqlbabel_refusals(
    tmp_path: Path, test_case: RunOnTextE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="run_on_snowflake", repo_files=SNOWFLAKE_FILES
    )

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert test_case.expected_text in _DURATION.sub("", result.stdout), result.stdout


@pytest.mark.parametrize(
    "test_case",
    (
        RunOnTextE2ETestCase(
            description="local runs every other test, converted in worker processes",
            command=("test", "--sql", "--run-on", "local"),
            expected_exit_code=2,
            expected_text="8 passed \u00b7 1 couldn't run locally \u00b7 0 failed",
        ),
        RunOnTextE2ETestCase(
            description="local runs the other test, converted in this process",
            command=(
                "test",
                "--sql",
                "--run-on",
                "local",
                "--select",
                "test_order_status_1",
                "test_order_status_5",
            ),
            expected_exit_code=2,
            expected_text="1 passed \u00b7 1 couldn't run locally \u00b7 0 failed",
        ),
        RunOnTextE2ETestCase(
            description="verbose names the test, the panic and whose bug it is",
            command=("test", "--sql", "--run-on", "local", "--verbose"),
            expected_exit_code=2,
            expected_text=(
                "is not a char boundary  1 test   test_order_status_5\n"
                "   = note: SQLBabel panicked while converting the test's SQL. This is a bug in "
                "SQLBabel, not a mistake in the project's SQL"
            ),
        ),
        RunOnTextE2ETestCase(
            description="inspect sends the test to the warehouse with the panic",
            command=("test", "--sql", "--inspect"),
            expected_exit_code=0,
            expected_text=(
                "test_order_status_5\n"
                "  runs on: warehouse  (SQLBabel bug: start byte index 4 is not a char boundary)\n"
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_sqlbabel_panics_on_one_test_when_testing_locally_then_only_that_test_leaves_duckdb(
    tmp_path: Path, test_case: RunOnTextE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="run_on_sqlbabel_panic", repo_files=_NINE_TESTS
    )
    site: Path = tmp_path / "site"
    site.mkdir()
    _ = (site / "sitecustomize.py").write_text(_SQLBABEL_PANICS, encoding="utf-8")

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command),
        project_dir=project,
        env={
            "PYTHONPATH": os.pathsep.join(filter(None, (str(site), os.environ.get("PYTHONPATH"))))
        },
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert test_case.expected_text in _DURATION.sub("", result.stdout), result.stdout


@pytest.mark.parametrize(
    "test_case",
    (
        ConvertedStatementE2ETestCase(
            description="a subquery beside a VARIANT step: inspect places the test locally",
            repo_files=_SUBQUERY_BESIDE_VARIANT_STEP,
            command=("test", "--sql", "--inspect"),
            expected_exit_code=0,
            expected_text="test_order_scores\n  runs on: local\n",
        ),
        ConvertedStatementE2ETestCase(
            description="a subquery beside a VARIANT step: the test runs and passes in DuckDB",
            repo_files=_SUBQUERY_BESIDE_VARIANT_STEP,
            command=("test", "--sql", "--run-on", "local"),
            expected_exit_code=0,
            expected_text="PASS=1  FAIL=0  TOTAL=1",
        ),
        ConvertedStatementE2ETestCase(
            description="a multibyte timestamp offset: inspect places the test locally",
            repo_files=_MULTIBYTE_TIMESTAMP_OFFSET,
            command=("test", "--sql", "--inspect"),
            expected_exit_code=0,
            expected_text="test_order_times\n  runs on: local\n",
        ),
        ConvertedStatementE2ETestCase(
            description="a multibyte timestamp offset: the run reports the test it can't run",
            repo_files=_MULTIBYTE_TIMESTAMP_OFFSET,
            command=("test", "--sql", "--run-on", "local"),
            expected_exit_code=2,
            expected_text="0 passed · 1 couldn't run locally · 0 failed",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_statement_sqlbabel_once_panicked_on_when_testing_locally_then_the_run_finishes(
    tmp_path: Path, test_case: ConvertedStatementE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="run_on_converted_statement",
        repo_files=test_case.repo_files,
    )

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert test_case.expected_text in _DURATION.sub("", result.stdout), result.stdout


@pytest.mark.parametrize(
    "test_case",
    (
        LocalPythonUdfE2ETestCase(
            description="a Python UDF runs in DuckDB, a NULL name staying NULL",
            packages="[]",
            command=("test", "--sql", "--run-on", "local", "--select", "test_loud_customers"),
            expected_exit_code=0,
            expected_text="PASS=1  FAIL=0  TOTAL=1",
        ),
        LocalPythonUdfE2ETestCase(
            description="the UDF's own result is compared, so a wrong expectation fails",
            packages="[]",
            command=("test", "--sql", "--run-on", "local", "--select", "test_quiet_customers"),
            expected_exit_code=1,
            expected_text="PASS=0  FAIL=1  TOTAL=1",
        ),
        LocalPythonUdfE2ETestCase(
            description="a scenario calling the UDF runs it in DuckDB",
            packages="[]",
            command=("scenario", "test", "--run-on", "local", "loud_customers__shouted"),
            expected_exit_code=0,
            expected_text="PASS=1  FAIL=0  TOTAL=1",
        ),
        LocalPythonUdfE2ETestCase(
            description="a scenario compares the UDF's own result, so a wrong expectation fails",
            packages="[]",
            command=("scenario", "test", "--run-on", "local", "loud_customers__quiet"),
            expected_exit_code=1,
            expected_text="PASS=0  FAIL=1  TOTAL=1",
        ),
        LocalPythonUdfE2ETestCase(
            description="a scenario calling a UDF whose package is missing names it",
            packages='["sqlbuild-absent-package"]',
            command=(
                "scenario",
                "test",
                "--run-on",
                "local",
                "--verbose",
                "loud_customers__shouted",
            ),
            expected_exit_code=2,
            expected_text="whose package sqlbuild-absent-package is not installed where the tests",
        ),
        LocalPythonUdfE2ETestCase(
            description="without numpy a test calling the UDF is refused before it runs",
            packages="[]",
            command=(
                "test",
                "--sql",
                "--run-on",
                "local",
                "--verbose",
                "--select",
                "test_loud_customers",
            ),
            expected_exit_code=2,
            expected_text="which DuckDB registers only with numpy, not installed where the tests run",
            site_files=_WITHOUT_NUMPY,
        ),
        LocalPythonUdfE2ETestCase(
            description="without numpy a scenario calling the UDF is refused before it runs",
            packages="[]",
            command=(
                "scenario",
                "test",
                "--run-on",
                "local",
                "--verbose",
                "loud_customers__shouted",
            ),
            expected_exit_code=2,
            expected_text="which DuckDB registers only with numpy, not installed where the tests run",
            site_files=_WITHOUT_NUMPY,
        ),
        LocalPythonUdfE2ETestCase(
            description="without numpy a test calling CHECK_XML can't run locally and says why",
            packages="[]",
            command=(
                "test",
                "--sql",
                "--run-on",
                "local",
                "--verbose",
                "--select",
                "test_note_checks",
            ),
            expected_exit_code=2,
            expected_text="the test calls SQLBabel function CHECK_XML, which DuckDB could not register",
            site_files=_WITHOUT_NUMPY,
            project_files=tuple(_XML_CHECK.items()),
        ),
        LocalPythonUdfE2ETestCase(
            description="without numpy a scenario calling CHECK_XML can't run locally and says why",
            packages="[]",
            command=("scenario", "test", "--run-on", "local", "--verbose", "note_checks__xml"),
            expected_exit_code=2,
            expected_text="the test calls SQLBabel function CHECK_XML, which DuckDB could not register",
            site_files=_WITHOUT_NUMPY,
            project_files=tuple(_XML_CHECK.items()),
        ),
        LocalPythonUdfE2ETestCase(
            description="a UDF whose packages are installed locally runs in DuckDB",
            packages='["duckdb"]',
            command=("test", "--sql", "--inspect", "--select", "test_loud_customers"),
            expected_exit_code=0,
            expected_text="test_loud_customers\n  runs on: local\n",
        ),
        LocalPythonUdfE2ETestCase(
            description="inspect --json reports a plan that runs fully locally",
            packages='["duckdb"]',
            command=("test", "--sql", "--inspect", "--json", "--select", "test_loud_customers"),
            expected_exit_code=0,
            expected_text='"routing": "local",\n  "selected": 1,',
        ),
        LocalPythonUdfE2ETestCase(
            description="inspect --json without numpy names the warehouse function setup",
            packages='["duckdb"]',
            command=("test", "--sql", "--inspect", "--json", "--select", "test_loud_customers"),
            expected_exit_code=0,
            expected_text=(
                '"routing": "warehouse",\n  "selected": 1,\n  "errors": 0,\n'
                '  "warehouse_setup": {\n    "needed": true,\n    "functions": [\n      "shout"\n'
            ),
            site_files=_WITHOUT_NUMPY,
        ),
        LocalPythonUdfE2ETestCase(
            description="--run-on local inspect --json never asks for warehouse setup",
            packages='["duckdb"]',
            command=(
                "test",
                "--sql",
                "--run-on",
                "local",
                "--inspect",
                "--json",
                "--select",
                "test_loud_customers",
            ),
            expected_exit_code=0,
            expected_text=(
                '"routing": "local",\n  "selected": 1,\n  "errors": 0,\n'
                '  "warehouse_setup": {\n    "needed": false,\n    "functions": []\n'
            ),
            site_files=_WITHOUT_NUMPY,
        ),
        LocalPythonUdfE2ETestCase(
            description="scenario --run-on local inspect --json never asks for warehouse setup",
            packages='["duckdb"]',
            command=(
                "scenario",
                "test",
                "--run-on",
                "local",
                "--inspect",
                "--json",
                "loud_customers__shouted",
            ),
            expected_exit_code=0,
            expected_text=(
                '"routing": "local",\n  "selected": 1,\n  "errors": 0,\n'
                '  "warehouse_setup": {\n    "needed": false,\n    "functions": []\n'
            ),
            site_files=_WITHOUT_NUMPY,
        ),
        LocalPythonUdfE2ETestCase(
            description="inspect --json reports an empty selection",
            packages='["duckdb"]',
            command=(
                "test",
                "--sql",
                "--inspect",
                "--json",
                "--exclude",
                "test_loud_customers",
                "test_quiet_customers",
            ),
            expected_exit_code=0,
            expected_text='"routing": "empty",\n  "selected": 0,',
        ),
        LocalPythonUdfE2ETestCase(
            description="scenario inspect --json reports a scenario that runs locally",
            packages='["duckdb"]',
            command=("scenario", "test", "--inspect", "--json", "loud_customers__shouted"),
            expected_exit_code=0,
            expected_text='"routing": "local",\n  "selected": 1,',
        ),
        LocalPythonUdfE2ETestCase(
            description="scenario inspect --json without numpy names the warehouse function setup",
            packages='["duckdb"]',
            command=("scenario", "test", "--inspect", "--json", "loud_customers__shouted"),
            expected_exit_code=0,
            expected_text=(
                '"routing": "warehouse",\n  "selected": 1,\n  "errors": 0,\n'
                '  "warehouse_setup": {\n    "needed": true,\n    "functions": [\n      "shout"\n'
            ),
            site_files=_WITHOUT_NUMPY,
        ),
        LocalPythonUdfE2ETestCase(
            description="scenario inspect --json plans warehouse routing with no connection",
            packages='["duckdb"]',
            command=(
                "scenario",
                "test",
                "--run-on",
                "warehouse",
                "--inspect",
                "--json",
                "loud_customers__shouted",
            ),
            expected_exit_code=0,
            expected_text='"routing": "warehouse",\n  "selected": 1,',
            project_files=_NO_CONNECTION,
        ),
        LocalPythonUdfE2ETestCase(
            description="scenario inspect --json reports an empty selection",
            packages='["duckdb"]',
            command=(
                "scenario",
                "test",
                "--inspect",
                "--json",
                "--exclude",
                "loud_customers__shouted",
                "loud_customers__quiet",
            ),
            expected_exit_code=0,
            expected_text='"routing": "empty",\n  "selected": 0,',
        ),
        LocalPythonUdfE2ETestCase(
            description="a UDF whose package is missing locally needs the warehouse",
            packages='["sqlbuild-absent-package"]',
            command=("test", "--sql", "--inspect", "--select", "test_loud_customers"),
            expected_exit_code=0,
            expected_text=(
                "test_loud_customers\n  runs on: warehouse  (project function: shout)\n"
            ),
        ),
        LocalPythonUdfE2ETestCase(
            description="--run-on local names the missing package",
            packages='["sqlbuild-absent-package"]',
            command=(
                "test",
                "--sql",
                "--run-on",
                "local",
                "--verbose",
                "--select",
                "test_loud_customers",
            ),
            expected_exit_code=2,
            expected_text="whose package sqlbuild-absent-package is not installed where the tests",
        ),
        LocalPythonUdfE2ETestCase(
            description="a UDF whose package pin the local version satisfies runs in DuckDB",
            packages=f'["duckdb=={_DUCKDB}"]',
            command=("test", "--sql", "--run-on", "local", "--select", "test_loud_customers"),
            expected_exit_code=0,
            expected_text="PASS=1  FAIL=0  TOTAL=1",
        ),
        LocalPythonUdfE2ETestCase(
            description="a UDF pinned to another version than installed names both",
            packages='["duckdb<1"]',
            command=("test", "--sql", "--run-on", "local", "--verbose"),
            expected_exit_code=2,
            expected_text=(
                f"whose package duckdb<1 does not match duckdb {_DUCKDB}, installed where the tests"
            ),
        ),
        LocalPythonUdfE2ETestCase(
            description="a UDF declaring another Python than the local one names both",
            packages="[]",
            command=("test", "--sql", "--run-on", "local", "--verbose"),
            expected_exit_code=2,
            expected_text=f"whose runtime version 3.9 is not the Python {LOCAL_PYTHON} the tests",
            runtime_version="3.9",
        ),
        LocalPythonUdfE2ETestCase(
            description="a package installed without a version keeps the test off DuckDB",
            packages='["sqlbuild-unversioned"]',
            command=("test", "--sql", "--run-on", "local", "--verbose"),
            expected_exit_code=2,
            expected_text="whose package sqlbuild-unversioned has no version the tests can check",
            site_files=_UNVERSIONED_PACKAGE,
        ),
        LocalPythonUdfE2ETestCase(
            description="a warehouse run never reads the UDF's package versions",
            packages='["sqlbuild-unversioned"]',
            command=("test", "--sql", "--run-on", "warehouse", "--inspect"),
            expected_exit_code=0,
            expected_text="test_loud_customers\n  runs on: warehouse\n",
            site_files=_UNVERSIONED_PACKAGE,
        ),
        LocalPythonUdfE2ETestCase(
            description="a UDF whose code does not load locally keeps every test calling it off",
            packages="[]",
            command=("test", "--sql", "--run-on", "local"),
            expected_exit_code=2,
            expected_text="0 passed · 2 couldn't run locally · 0 failed",
            imports="import _snowflake\n",
        ),
        LocalPythonUdfE2ETestCase(
            description="--run-on local names the import that failed",
            packages="[]",
            command=("test", "--sql", "--run-on", "local", "--verbose"),
            expected_exit_code=2,
            expected_text=(
                "whose Python code does not load where the tests run: "
                "ModuleNotFoundError: No module named '_snowflake'"
            ),
            imports="import _snowflake\n",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_snowflake_python_udf_when_testing_locally_then_duckdb_runs_it_or_names_why_not(
    tmp_path: Path, test_case: LocalPythonUdfE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="run_on_python_udf",
        repo_files={
            **python_udf_files(
                packages=test_case.packages,
                imports=test_case.imports,
                runtime_version=test_case.runtime_version or LOCAL_PYTHON,
            ),
            **dict(test_case.project_files),
        },
    )

    site: Path = tmp_path / "site"
    for relative_path, text in test_case.site_files:
        site_file: Path = site / relative_path
        site_file.parent.mkdir(parents=True, exist_ok=True)
        _ = site_file.write_text(text, encoding="utf-8")

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command),
        project_dir=project,
        env={
            "PYTHONPATH": os.pathsep.join(filter(None, (str(site), os.environ.get("PYTHONPATH"))))
        },
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert test_case.expected_text in _DURATION.sub("", result.stdout), result.stdout


@pytest.mark.parametrize(
    "test_case",
    (
        RunOnTextE2ETestCase(
            description="inspect sends a test reading an unmocked declared source to the warehouse",
            command=("test", "--sql", "--inspect", "--select", "test_order_customers_unmocked"),
            expected_exit_code=0,
            expected_text=(
                "test_order_customers_unmocked\n"
                "  runs on: warehouse  (warehouse relation: RAW.SHOP.CUSTOMERS)\n"
            ),
        ),
        RunOnTextE2ETestCase(
            description="--run-on local refuses a test reading an unmocked declared source",
            command=(
                "test",
                "--sql",
                "--run-on",
                "local",
                "--select",
                "test_order_customers_unmocked",
            ),
            expected_exit_code=2,
            expected_text=(
                "  [1] read it through `__source()` or `__ref()` in the model,"
                " and give the test rows for it\n"
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_snowflake_test_reading_an_unmocked_source_when_testing_then_it_needs_the_warehouse(
    tmp_path: Path, test_case: RunOnTextE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="run_on_snowflake_unmocked",
        repo_files={**SNOWFLAKE_FILES, **UNMOCKED_SOURCE_FILES},
    )

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project
    )

    output: str = _DURATION.sub("", result.stdout + result.stderr)
    assert result.returncode == test_case.expected_exit_code, output
    assert test_case.expected_text in output, output


@pytest.mark.parametrize(
    "test_case",
    (
        RunOnTextE2ETestCase(
            description="auto sends a test whose guard raises in DuckDB to the warehouse",
            command=("test", "--sql", "--select", "test_order_statuses"),
            expected_exit_code=2,
            expected_text=(
                "  note: 1 test moved to the warehouse while running: SQLBabel guard 1"
                " (--verbose for why)\n"
                "\n"
                "  Not run (1): needs the warehouse (no connection)\n"
            ),
        ),
        RunOnTextE2ETestCase(
            description="--run-on local makes a test whose guard raises an error naming the guard",
            command=("test", "--sql", "--run-on", "local", "--select", "test_order_statuses"),
            expected_exit_code=2,
            expected_text="Tool gaps (1 test):\n  SQLBabel guard: array_agg_order ",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_snowflake_test_whose_guard_raises_when_testing_then_it_needs_the_warehouse(
    tmp_path: Path, test_case: RunOnTextE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="run_on_snowflake_guarded",
        repo_files={**SNOWFLAKE_FILES, **GUARDED_FILES},
    )

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project
    )

    output: str = _DURATION.sub("", result.stdout + result.stderr)
    assert result.returncode == test_case.expected_exit_code, output
    assert test_case.expected_text in output, output


@pytest.mark.parametrize(
    "test_case",
    (
        RunOnFallbackProgressE2ETestCase(
            description="one test at a time",
            concurrency="1",
            expected_row=(
                "  note: 1 test moved to the warehouse while running: SQLBabel guard 1"
                " (--verbose for why)\n"
            ),
            expected_starts=0,
            expected_assertion_lines=0,
        ),
        RunOnFallbackProgressE2ETestCase(
            description="four tests at a time",
            concurrency="4",
            expected_row=(
                "  note: 1 test moved to the warehouse while running: SQLBabel guard 1"
                " (--verbose for why)\n"
            ),
            expected_starts=0,
            expected_assertion_lines=0,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_auto_test_that_falls_back_when_testing_then_only_its_warehouse_attempt_shows(
    tmp_path: Path, test_case: RunOnFallbackProgressE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="run_on_snowflake_fallback_progress",
        repo_files={**SNOWFLAKE_FILES, **GUARDED_FILES},
    )

    result: CompletedProcess[str] = run_sqb(
        command=(
            "--no-color",
            "test",
            "--sql",
            "--concurrency",
            test_case.concurrency,
            "--select",
            "test_order_statuses",
        ),
        project_dir=project,
    )

    output: str = _DURATION.sub("", result.stdout + result.stderr)
    assert test_case.expected_row in output, output
    assert output.count("test_order_statuses START") == test_case.expected_starts, output
    assert output.count("SQL test assertion") == test_case.expected_assertion_lines, output


@pytest.mark.parametrize(
    "test_case",
    (
        RunOnLocalJsonE2ETestCase(
            description="Snowflake tests report where they ran, why, and SQLBabel's refusals",
            project="snowflake",
            expected_exit_code=2,
            expected_placements={
                "test_order_status": ("pass", "local", None),
                "test_stg_orders": (
                    "error",
                    "local",
                    "a known difference that isn't allowed: fn:HASH",
                ),
                "test_stg_order_flags": (
                    "error",
                    "local",
                    "a known difference that isn't allowed: fn:HASH",
                ),
            },
            expected_counts=(3, 0),
            expected_refusal_places=frozenset(
                {
                    ("SBL0008", "fn:HASH", "sql/models/staging/stg_orders.sql", 6),
                    ("SBL0008", "fn:HASH", "sql/models/staging/stg_order_flags.sql", 5),
                }
            ),
            expected_refused_tests=("test_stg_order_flags", "test_stg_orders"),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_project_when_testing_locally_with_json_then_reports_where_and_why(
    tmp_path: Path, test_case: RunOnLocalJsonE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="run_on_json", repo_files=_PROJECTS[test_case.project]
    )

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", "test", "--sql", "--run-on", "local", "--json"),
        project_dir=project,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    payload: dict[str, object] = json.loads(result.stdout)
    assert check_placements(payload["checks"]) == test_case.expected_placements  # type: ignore[arg-type]
    summary: dict[str, int] = payload["summary"]  # type: ignore[assignment]
    assert (summary["local_count"], summary["warehouse_count"]) == test_case.expected_counts
    assert refusal_places(payload["refusals"]) == test_case.expected_refusal_places  # type: ignore[arg-type]
    assert refused_tests(payload["refusals"]) == list(test_case.expected_refused_tests)  # type: ignore[arg-type]


@pytest.mark.parametrize(
    "test_case",
    (
        ScenarioRunOnFlagsE2ETestCase(
            description="--local is gone",
            command=("scenario", "test", "--local"),
            expected_fragment="unrecognized arguments: --local",
        ),
        ScenarioRunOnFlagsE2ETestCase(
            description="--strict is gone",
            command=("scenario", "test", "--strict"),
            expected_fragment="unrecognized arguments: --strict",
        ),
        ScenarioRunOnFlagsE2ETestCase(
            description="local runs keep no warehouse artifacts to retain",
            command=("scenario", "test", "--run-on", "local", "--retain"),
            expected_fragment="scenario test --run-on local does not support --retain",
        ),
        ScenarioRunOnFlagsE2ETestCase(
            description="snapshot sync is gone",
            command=("scenario", "test", "--sync-snapshots"),
            expected_fragment="unrecognized arguments: --sync-snapshots",
        ),
        ScenarioRunOnFlagsE2ETestCase(
            description="scenario capture is gone",
            command=("scenario", "capture"),
            expected_fragment="invalid choice: 'capture'",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_scenario_run_on_flags_when_combined_then_refuses_unsupported_ones(
    tmp_path: Path, test_case: ScenarioRunOnFlagsE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="scenario_run_on",
        repo_files=build_scenario_project_files(),
    )

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project
    )

    assert result.returncode != 0
    assert test_case.expected_fragment in result.stdout + result.stderr


if __name__ == "__main__":
    pytest.main([__file__, "-vv"])


@pytest.mark.parametrize(
    "test_case",
    (
        LocalTestInputsE2ETestCase(
            description="an allowed known difference runs the test locally and says so",
            project_toml_suffix=_ALLOW_HASH,
            extra_files={},
            command=("test", "--sql", "--run-on", "local", "--select", "test_stg_orders"),
            expected_exit_code=0,
            expected_text="relied on: HASH (allowed)  1 real model",
        ),
        LocalTestInputsE2ETestCase(
            description="inspect lists the allowance a local test relies on",
            project_toml_suffix=_ALLOW_HASH,
            extra_files={},
            command=("test", "--sql", "--inspect", "--select", "test_stg_orders"),
            expected_exit_code=0,
            expected_text="test_stg_orders\n  runs on: local\n  relied on: HASH (allowed)\n",
        ),
        LocalTestInputsE2ETestCase(
            description="an override in tests/overrides runs the test locally and says so",
            project_toml_suffix="",
            extra_files={"tests/overrides/hash.sql": _HASH_OVERRIDE},
            command=("test", "--sql", "--run-on", "local", "--select", "test_stg_orders"),
            expected_exit_code=0,
            expected_text="relied on: HASH (override)  1 real model",
        ),
        LocalTestInputsE2ETestCase(
            description="a scenario's NOT IN over a column only declared NOT NULL can't run locally",
            project_toml_suffix="",
            extra_files=_NOT_IN_DECLARED,
            command=("scenario", "test", "--run-on", "local"),
            expected_exit_code=2,
            expected_text="SBL0003  SQLBabel can't convert IN for these types",
        ),
        LocalTestInputsE2ETestCase(
            description="allowing not_in_nullable runs that scenario locally",
            project_toml_suffix="\n[testing.local]\nallow = { not_in_nullable = true }\n",
            extra_files=_NOT_IN_DECLARED,
            command=("scenario", "test", "--run-on", "local"),
            expected_exit_code=0,
            expected_text="order_openness__cancelled  PASS     local",
        ),
        LocalTestInputsE2ETestCase(
            description="SQLBabel's own Python functions, such as CHECK_XML, run locally",
            project_toml_suffix="",
            extra_files=_XML_CHECK,
            command=("test", "--sql", "--run-on", "local", "--select", "test_note_checks"),
            expected_exit_code=0,
            expected_text="test_note_checks      PASS     local",
        ),
        LocalTestInputsE2ETestCase(
            description="warehouse runs ignore the allowance",
            project_toml_suffix=_ALLOW_HASH,
            extra_files={},
            command=(
                "test",
                "--sql",
                "--inspect",
                "--run-on",
                "warehouse",
                "--select",
                "test_stg_orders",
            ),
            expected_exit_code=0,
            expected_text="test_stg_orders\n  runs on: warehouse\n",
        ),
        LocalTestInputsE2ETestCase(
            description="an allowance naming no known difference fails compile",
            project_toml_suffix="\n[testing.local]\nallow = { hsh = true }\n",
            extra_files={},
            command=("compile",),
            expected_exit_code=1,
            expected_text=(
                "[testing.local] allow in sqlbuild_project.toml names no known difference "
                "`hsh`; did you mean `hash`?"
            ),
        ),
        LocalTestInputsE2ETestCase(
            description="two overrides of one function fail compile, naming both files",
            project_toml_suffix="",
            extra_files={
                "tests/overrides/hash.sql": _HASH_OVERRIDE,
                "tests/overrides/hash_again.sql": _HASH_OVERRIDE,
            },
            command=("compile",),
            expected_exit_code=1,
            expected_text=(
                "overrides tests/overrides/hash.sql and tests/overrides/hash_again.sql both "
                "replace HASH"
            ),
        ),
        LocalTestInputsE2ETestCase(
            description="an override SQLBabel can't read fails compile, naming the file",
            project_toml_suffix="",
            extra_files={"tests/overrides/hash.sql": "FUNCTION (\n  replaces HASH\n);\nhash(x)\n"},
            command=("compile",),
            expected_exit_code=1,
            expected_text="tests/overrides/hash.sql: override hash: needs `dialect duckdb`",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_local_test_allowances_and_overrides_when_testing_then_sqlbabel_uses_them(
    tmp_path: Path, test_case: LocalTestInputsE2ETestCase
) -> None:
    files: dict[str, str] = {
        **SNOWFLAKE_FILES,
        **test_case.extra_files,
        "sqlbuild_project.toml": SNOWFLAKE_FILES["sqlbuild_project.toml"]
        + test_case.project_toml_suffix,
    }
    project: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="local_inputs", repo_files=files
    )

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert test_case.expected_text in _DURATION.sub("", result.stdout + result.stderr), (
        result.stdout + result.stderr
    )


@pytest.mark.parametrize(
    "test_case",
    (
        LocalTestInputsE2ETestCase(
            description="a DuckDB project can't allow SQLBabel known differences",
            project_toml_suffix=_ALLOW_HASH,
            extra_files={},
            command=("compile",),
            expected_exit_code=1,
            expected_text=(
                "[testing.local] allow in sqlbuild_project.toml allows SQLBabel known "
                "differences when local tests convert Snowflake SQL, and this is a duckdb project"
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_duckdb_project_with_local_test_allowances_when_compiling_then_it_fails(
    tmp_path: Path, test_case: LocalTestInputsE2ETestCase
) -> None:
    project: Path = prepare_waffle_shop(tmp_path=tmp_path)
    config: Path = project / "sqlbuild_project.toml"
    config.write_text(config.read_text() + test_case.project_toml_suffix)

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert test_case.expected_text in result.stdout + result.stderr, result.stdout + result.stderr


@pytest.mark.parametrize(
    "test_case",
    (
        RefusalReportE2ETestCase(
            description="the summary groups causes by who can act; the file keeps every place",
            expected_summary=(
                "Allow a known difference (2 tests):\n"
                "  SBL0008  HASH gives a different value in DuckDB "
            ),
            expected_report="   1. @py.status_hash  macro, 1 test \u00b7 1 model\n",
            runnable_test="test_order_status",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_refused_tests_when_testing_locally_then_summarises_and_writes_the_full_report(
    tmp_path: Path, test_case: RefusalReportE2ETestCase
) -> None:
    """The default output fits a screen, the full report is in its file, and a clean run removes it."""

    project: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="run_on_refusal_report", repo_files=SNOWFLAKE_FILES
    )
    report_file: Path = project / "target" / "test-refusals.txt"

    refused: CompletedProcess[str] = run_sqb(
        command=("--no-color", "test", "--sql", "--run-on", "local"), project_dir=project
    )
    report: str = report_file.read_text(encoding="utf-8")
    cleared: CompletedProcess[str] = run_sqb(
        command=(
            "--no-color",
            "test",
            "--sql",
            "--run-on",
            "local",
            "--select",
            test_case.runnable_test,
        ),
        project_dir=project,
    )

    assert refused.returncode == 2, refused.stdout + refused.stderr
    assert test_case.expected_summary in refused.stdout, refused.stdout
    assert refused.stdout.count("target/test-refusals.txt") == 1, refused.stdout
    assert "= used by" not in refused.stdout, refused.stdout
    assert test_case.expected_report in report, report
    assert cleared.returncode == 0, cleared.stdout + cleared.stderr
    assert not report_file.exists()


@pytest.mark.parametrize(
    "test_case",
    (
        RunOnTextE2ETestCase(
            description="scalar, nested and table functions run in DuckDB and decide each test",
            command=(
                "test",
                "--sql",
                "--run-on",
                "local",
                "--select",
                "test_order_quantities_raised",
                "test_order_quantities_unraised",
                "even_quantities",
            ),
            expected_exit_code=1,
            expected_text="PASS=2  FAIL=1  TOTAL=3",
        ),
        RunOnTextE2ETestCase(
            description="a function whose body does not convert names it, its file and why",
            command=(
                "test",
                "--sql",
                "--run-on",
                "local",
                "--verbose",
                "--select",
                "test_order_accounts",
            ),
            expected_exit_code=2,
            expected_text=(
                "the test calls project function account_tag, whose body in "
                "sql/functions/sql/account_tag.sql SQLBabel cannot convert: "
                "SBL0002: no rule converts CURRENT_ACCOUNT"
            ),
        ),
        RunOnTextE2ETestCase(
            description="a function calling a Python function stays on the warehouse",
            command=("test", "--run-on", "local", "--verbose", "--select", "wrap_shouts"),
            expected_exit_code=2,
            expected_text=(
                "the test calls project function wrap, which calls Python function shout, "
                "which a DuckDB macro cannot call"
            ),
        ),
        RunOnTextE2ETestCase(
            description="a function naming a table without __source stays on the warehouse",
            command=(
                "test",
                "--run-on",
                "local",
                "--verbose",
                "--select",
                "raw_order_ids_from_one",
            ),
            expected_exit_code=2,
            expected_text=(
                "the test calls project function raw_order_ids, whose body in "
                "sql/functions/sql/raw_order_ids.sql SQLBabel cannot convert: "
                "SBL0004: relation `RAW.SHOP.ORDERS` has no known columns"
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_snowflake_sql_functions_when_testing_locally_then_duckdb_runs_their_macros(
    tmp_path: Path, test_case: RunOnTextE2ETestCase
) -> None:
    project: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="run_on_sql_functions", repo_files=_SQL_FUNCTIONS
    )

    result: CompletedProcess[str] = run_sqb(
        command=("--no-color", *test_case.command), project_dir=project
    )

    output: str = _DURATION.sub("", result.stdout + result.stderr)
    assert result.returncode == test_case.expected_exit_code, output
    assert test_case.expected_text in output, output
