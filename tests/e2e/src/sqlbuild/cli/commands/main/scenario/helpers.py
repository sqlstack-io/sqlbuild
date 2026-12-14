"""Helpers for sqb scenario command e2e tests."""

from __future__ import annotations

import json
import os
import re
import signal
import subprocess
import sys
import time
from collections import defaultdict
from itertools import takewhile
from pathlib import Path
from typing import IO, Any, NamedTuple

from sqlbuild._native import COMPILE_REUSE_DISABLE_ENV_VAR as REUSE_DISABLE_ENV_VAR
from tests.e2e.src.sqlbuild.cli.commands.main.scenario._test_types import (
    ScenarioPromotionE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    prepare_inline_project,
    query_duckdb,
    run_sqb,
)


def prepare_namespace_project(tmp_path: Path) -> Path:
    """Create the shared-schema namespace test project."""
    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="scenario_namespaces",
        repo_files=build_scenario_project_files(),
    )


def change_namespace_fixture(project: Path) -> None:
    """Give the second job different inputs and an independently correct expectation."""
    scenario: Path = project / "tests/scenarios/order_totals_pass.sql"
    scenario.write_text(
        scenario.read_text()
        .replace("10 AS amount", "22 AS amount")
        .replace("15 AS total_amount", "27 AS total_amount")
    )


def run_namespaced_scenario(project: Path, namespace: str, *, retain: bool = False) -> None:
    """Run the real CLI and verify machine output and progress attribution."""
    retain_args: tuple[str, ...] = {True: ("--retain",), False: ()}[retain]
    result: subprocess.CompletedProcess[str] = run_sqb(
        project_dir=project,
        command=(
            "--no-color",
            "scenario",
            "test",
            "--run-on",
            "warehouse",
            "order_totals_pass",
            "--scenario-namespace",
            namespace,
            "--json",
            *retain_args,
        ),
    )
    assert result.returncode == 0, result.stdout + result.stderr
    payload: dict[str, object] = json.loads(result.stdout)
    assert payload["execution"] == {
        "scenario_namespace": namespace,
        "scenario_namespace_source": "cli",
    }
    assert f"namespace  {namespace} (from cli)" in result.stderr


def run_scenario_test_command(
    *, project_dir: Path, run_on: str, scenario_name: str
) -> subprocess.CompletedProcess[str]:
    """Run `sqb scenario test` for one scenario where `run_on` asks."""

    return run_sqb(
        command=("--no-color", "scenario", "test", "--run-on", run_on, scenario_name),
        project_dir=project_dir,
    )


def build_scenario_project_files() -> dict[str, str]:
    """Build an inline project with passing and failing SQL scenarios."""

    return {
        "sqlbuild_project.toml": (
            'name = "scenario_demo"\n'
            'adapter = "duckdb"\n\n'
            "[connection]\n"
            'database = "scenario_demo.duckdb"\n\n'
            "[defaults]\n"
            'materialized = "table"\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
            "    schema: main\n    table: raw_orders\n"
        ),
        "sql/models/orders.sql": (
            "MODEL (description 'Test model orders.', materialized table);\n\n"
            "SELECT\n"
            "  id AS order_id,\n"
            "  amount\n"
            'FROM __source("raw_orders")\n'
        ),
        "sql/models/order_totals.sql": (
            "MODEL (description 'Test model order_totals.', materialized table);\n\n"
            "SELECT\n"
            "  SUM(amount) AS total_amount\n"
            'FROM __ref("orders")\n'
        ),
        "tests/scenarios/order_totals_pass.sql": (
            'SCENARIO (description "Order totals scenario", tags ["scenario"]);\n\n'
            "WITH\n"
            "__source__raw_orders AS (\n"
            "  SELECT 1 AS id, 10 AS amount\n"
            "  UNION ALL\n"
            "  SELECT 2 AS id, 5 AS amount\n"
            "),\n"
            "__expected__order_totals AS (\n"
            "  SELECT 15 AS total_amount\n"
            ")\n"
            "SELECT 1\n"
        ),
        "tests/scenarios/nested/orders_assert_pass.sql": (
            "SCENARIO (description 'Test scenario orders_assert_pass.');\n\n"
            "WITH\n"
            "__source__raw_orders AS (\n"
            "  SELECT 1 AS id, 10 AS amount\n"
            "),\n"
            "__assert__no_negative_orders AS (\n"
            '  SELECT * FROM __ref("orders") WHERE amount < 0\n'
            ")\n"
            "SELECT 1\n"
        ),
        "tests/scenarios/order_totals_fail.sql": (
            "SCENARIO (description 'Test scenario order_totals_fail.');\n\n"
            "WITH\n"
            "__source__raw_orders AS (\n"
            "  SELECT 1 AS id, 10 AS amount\n"
            "),\n"
            "__expected__order_totals AS (\n"
            "  SELECT 11 AS total_amount\n"
            ")\n"
            "SELECT 1\n"
        ),
    }


def build_partial_fixture_scenario_project_files() -> dict[str, str]:
    """Build a scenario whose required nullable source column is omitted."""

    return {
        "sqlbuild_project.toml": (
            'name = "partial_fixture_scenario"\n'
            'adapter = "duckdb"\n\n'
            "[connection]\n"
            'database = "partial_fixture_scenario.duckdb"\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_orders\n    description: Test source raw_orders.\n"
            "    schema: main\n"
            "    table: raw_orders\n"
            "    columns:\n"
            "      - name: order_id\n        type: INTEGER\n        nullable: false\n"
            "      - name: status\n        type: VARCHAR\n"
        ),
        "sql/models/orders.sql": (
            'MODEL (description "Test model orders.");\n\n'
            'SELECT order_id, status FROM __source("raw_orders")\n'
        ),
        "tests/scenarios/partial_orders.sql": (
            "SCENARIO (description 'Test scenario partial_orders.');\n\n"
            "WITH\n"
            "__source__raw_orders AS (SELECT 1 AS order_id),\n"
            "__expected__orders AS (\n"
            "  SELECT 1 AS order_id, CAST(NULL AS VARCHAR) AS status\n"
            ")\n"
            "SELECT 1\n"
        ),
    }


def build_scenario_python_hooks_project_files() -> dict[str, str]:
    """Build an inline scenario project with a Python lifecycle hook."""

    repo_files: dict[str, str] = build_scenario_project_files()
    repo_files["sql/hooks/python/scenario_hooks.py"] = (
        "from sqlbuild.hooks import hook\n\n"
        "@hook\n"
        "def log_scenario_model(ctx):\n"
        "    '''Test hook log_scenario_model.'''\n    ctx.execute_sql(\n"
        '        f"CREATE TABLE {ctx.destination.schema}.scenario_hook_log AS "\n'
        "        f\"SELECT '{ctx.model_name}' AS model_name, '{ctx.phase}' AS phase\"\n"
        "    )\n"
    )
    repo_files["sql/models/orders.sql"] = (
        'MODEL (description "Test model orders.", '
        'materialized table, post_hooks [python("log_scenario_model")]);\n\n'
        "SELECT\n"
        "  id AS order_id,\n"
        "  amount\n"
        'FROM __source("raw_orders")\n'
    )
    return repo_files


def build_scenario_dependency_chain_project_files() -> dict[str, str]:
    """Build a three-model scenario with partial source fixtures and final checks."""

    repo_files: dict[str, str] = build_partial_fixture_scenario_project_files()
    repo_files["sql/models/orders_summary.sql"] = (
        'MODEL (description "Summarize fixture orders.", materialized table);\n'
        'SELECT order_id, status FROM __ref("orders")\n'
    )
    repo_files["sql/models/orders_final.sql"] = (
        'MODEL (description "Final scenario output.", materialized table);\n'
        'SELECT order_id, status FROM __ref("orders_summary")\n'
    )
    repo_files["tests/scenarios/partial_orders.sql"] = (
        "SCENARIO (description 'Check a dependency chain.');\n"
        "WITH helper AS (SELECT 1 AS order_id),\n"
        "__source__raw_orders AS (SELECT order_id FROM helper),\n"
        "__expected__orders_final AS (\n"
        "  SELECT 1 AS order_id, CAST(NULL AS VARCHAR) AS status\n"
        "),\n"
        '__assert__positive_ids AS (SELECT * FROM __ref("orders_final") WHERE order_id < 1)\n'
        "SELECT 1\n"
    )
    return repo_files


def build_real_warehouse_local_replay_project_files(
    *,
    project_toml: str,
    model_sql: str,
    scenario_sql: str,
    scenario_name: str = "transpilable_event_rollup",
) -> dict[str, str]:
    """Build an inline Snowflake scenario project that runs locally."""

    return {
        "sqlbuild_project.toml": project_toml,
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_events\n    description: Test source raw_events.\n"
            "    schema: raw\n    table: raw_events\n"
        ),
        "sql/models/event_rollup.sql": model_sql,
        f"tests/scenarios/{scenario_name}.sql": scenario_sql,
    }


def build_real_warehouse_remote_scenario_project_files(*, project_toml: str) -> dict[str, str]:
    """Build an inline scenario project for live remote scenario execution."""

    return {
        "sqlbuild_project.toml": project_toml,
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_events\n    description: Test source raw_events.\n"
            "    schema: raw\n    table: raw_events\n"
        ),
        "sql/models/stg_events.sql": (
            "MODEL (description 'Test model stg_events.', materialized view);\n\n"
            "SELECT customer_id, amount_cents\n"
            'FROM __source("raw_events")\n'
            "WHERE amount_cents >= 1000\n"
        ),
        "sql/models/event_rollup.sql": (
            "MODEL (description 'Test model event_rollup.', materialized table);\n\n"
            "SELECT\n"
            "  customer_id,\n"
            "  SUM(amount_cents) AS large_amount_cents,\n"
            "  COUNT(*) AS event_count\n"
            'FROM __ref("stg_events")\n'
            "GROUP BY customer_id\n"
        ),
        "tests/scenarios/remote_event_rollup.sql": (
            "SCENARIO (description 'Test scenario remote_event_rollup.');\n\n"
            "WITH\n"
            "__source__raw_events AS (\n"
            "  SELECT 10 AS customer_id, 1500 AS amount_cents\n"
            "  UNION ALL\n"
            "  SELECT 10 AS customer_id, 500 AS amount_cents\n"
            "),\n"
            "__expected__event_rollup AS (\n"
            "  SELECT 10 AS customer_id, 1500 AS large_amount_cents, 1 AS event_count\n"
            ")\n"
            "SELECT 1\n"
        ),
    }


def list_scenario_relation_names(*, db_path: Path) -> tuple[str, ...]:
    """Return DuckDB relation names owned by scenario artifact prefixes."""

    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT table_name FROM information_schema.tables "
            "WHERE table_schema = 'main' AND table_name LIKE '__sqb_%' "
            "ORDER BY table_name"
        ),
    )
    return tuple(str(row[0]) for row in rows)


def scenario_relation_name_by_suffix(*, db_path: Path, suffix: str) -> str:
    """Return one retained scenario relation name ending with the requested suffix."""

    names_by_suffix_match: defaultdict[bool, list[str]] = defaultdict(list)
    for relation_name in list_scenario_relation_names(db_path=db_path):
        names_by_suffix_match[relation_name.endswith(suffix)].append(relation_name)
    matches: tuple[str, ...] = tuple(names_by_suffix_match[True])
    assert len(matches) == 1
    return matches[0]


def scenario_relation_row_count(*, db_path: Path, relation_name: str) -> int:
    """Return row count for one retained scenario relation."""

    rows: list[tuple[object, ...]] = query_duckdb(
        db_path=db_path,
        sql=f'SELECT COUNT(*) FROM main."{relation_name}"',
    )
    return int(rows[0][0])


def assert_runtime_artifact_contains(
    *, project_dir: Path, relative_path: Path, expected_fragments: tuple[str, ...]
) -> None:
    """Assert a scenario runtime artifact exists and contains expected fragments."""

    artifact_path: Path = project_dir / relative_path
    assert artifact_path.exists(), f"missing runtime artifact: {artifact_path}"
    content: str = artifact_path.read_text(encoding="utf-8")
    expected_fragment: str
    for expected_fragment in expected_fragments:
        assert expected_fragment in content


def assert_local_duckdb_state(
    *,
    db_path: Path,
    expected_exists: bool,
    query_when_exists: bool,
    count_sql: str,
    expected_count: int,
    rows_sql: str | None = None,
    expected_rows: tuple[tuple[object, ...], ...] = (),
) -> None:
    """Assert retained local DuckDB state for a local scenario run."""

    assert db_path.exists() is expected_exists
    for _ in range(int(query_when_exists)):
        rows: list[tuple[object, ...]] = query_duckdb(db_path=db_path, sql=count_sql)
        assert rows == [(expected_count,)]
        for value_rows_sql in (rows_sql,) * int(rows_sql is not None):
            assert value_rows_sql is not None
            value_rows: list[tuple[object, ...]] = query_duckdb(db_path=db_path, sql=value_rows_sql)
            assert tuple(value_rows) == expected_rows


def assert_optional_local_replay_rows(
    *,
    project_dir: Path,
    scenario_name: str,
    local_rows_sql: str,
    expected_local_rows: tuple[tuple[object, ...], ...],
) -> None:
    """Assert local replay rows when a test case expects inspectable local output."""

    for query_sql in (local_rows_sql,) * int(bool(local_rows_sql)):
        rows: list[tuple[object, ...]] = query_duckdb(
            db_path=project_dir / "target" / "run" / "scenarios" / scenario_name / "local.duckdb",
            sql=query_sql,
        )
        assert tuple(rows) == expected_local_rows


def build_offline_snowflake_project_toml() -> str:
    """Return a Snowflake project config that compiles offline for local replay."""

    return (
        'name = "scenario_demo"\n'
        'adapter = "snowflake"\n\n'
        "[connection]\n"
        'account = "example"\n'
        'user = "example"\n'
        'database = "analytics"\n'
        'warehouse = "compute"\n\n'
        "[defaults]\n"
        'materialized = "table"\n'
        'database = "analytics"\n'
        'schema = "main"\n'
    )


def build_promotion_project_files(test_case: ScenarioPromotionE2ETestCase) -> dict[str, str]:
    """Build a one-model project whose scenario exercises table promotion settings."""

    return {
        "sqlbuild_project.toml": (
            'name = "scenario_promotion"\n'
            'adapter = "duckdb"\n\n'
            "[connection]\n"
            'database = "scenario_promotion.duckdb"\n\n'
            "[defaults]\n"
            'materialized = "table"\n'
            f"{test_case.defaults_config}\n"
            f"{test_case.settings_config}"
        ),
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_orders\n"
            "    description: Raw orders.\n"
            "    schema: main\n"
            "    table: raw_orders\n"
            "    columns:\n"
            "      - name: id\n"
            "        type: INTEGER\n"
            "      - name: amount\n"
            "        type: INTEGER\n"
        ),
        "sql/models/order_totals.sql": (
            "MODEL (\n"
            "  description 'Order totals.',\n"
            "  materialized table,\n"
            "  sql_analysis false,\n"
            f"{test_case.model_columns}"
            ");\n\n"
            "SELECT\n"
            "  CAST(SUM(amount) AS BIGINT) AS total_amount,\n"
            "  CAST(COUNT(*) AS BIGINT) AS order_count\n"
            'FROM __source("raw_orders")\n'
        ),
        "tests/scenarios/order_totals_pass.sql": (
            "SCENARIO (description 'Order totals scenario.');\n\n"
            "WITH\n"
            "__source__raw_orders AS (\n"
            "  SELECT 1 AS id, 10 AS amount\n"
            "  UNION ALL\n"
            "  SELECT 2 AS id, 5 AS amount\n"
            "),\n"
            "__expected__order_totals AS (\n"
            "  SELECT 15 AS total_amount, 2 AS order_count\n"
            ")\n"
            "SELECT 1\n"
        ),
    }


def scenario_result_lines(stdout: str) -> tuple[str, ...]:
    """Return scenario result rows and expectation rows without timings, in output order."""

    rows: list[str] = re.findall(
        r"^(?:order_|orders_|    expect|    expected |    assertion ).*$", stdout, re.M
    )
    return tuple(re.sub(r"\s+\d+\.\d\ds$", "", row).rstrip() for row in rows)


def build_empty_fixture_scenario_project_files(*, customer_columns_yaml: str) -> dict[str, str]:
    """Build a scenario that mocks one source as empty through `__empty_fixture()`."""

    return {
        "sqlbuild_project.toml": (
            'name = "scenario_empty_fixture"\n'
            'adapter = "duckdb"\n\n'
            "[connection]\n"
            'database = "scenario_empty_fixture.duckdb"\n\n'
            "[defaults]\n"
            'materialized = "table"\n\n'
            "[rules]\n"
            'select = ["SQLCLEAN021"]\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_orders\n"
            "    description: Raw orders.\n"
            "    schema: main\n"
            "    table: raw_orders\n"
            "    columns:\n"
            "      - name: id\n"
            "        type: INTEGER\n"
            "      - name: customer_id\n"
            "        type: INTEGER\n"
            "  - name: raw_customers\n"
            "    description: Raw customers.\n"
            "    schema: main\n"
            "    table: raw_customers\n"
            f"{customer_columns_yaml}"
        ),
        "sql/models/customer_orders.sql": (
            "MODEL (description 'Orders joined to known customers.', materialized table);\n\n"
            "SELECT o.id AS order_id, c.name AS customer_name\n"
            'FROM __source("raw_orders") AS o\n'
            'JOIN __source("raw_customers") AS c ON c.id = o.customer_id\n'
        ),
        "tests/scenarios/orders_without_customers.sql": (
            "SCENARIO (description 'Orders without known customers produce no rows.');\n\n"
            "WITH\n"
            "__source__raw_orders AS (\n"
            "  SELECT 1 AS id, 7 AS customer_id\n"
            "),\n"
            "__source__raw_customers AS (\n"
            "  SELECT * FROM __empty_fixture()\n"
            "),\n"
            "__assert__no_unmatched_orders AS (\n"
            '  SELECT order_id FROM __ref("customer_orders")\n'
            ")\n"
            "SELECT 1\n"
        ),
    }


INTERRUPT_HOOK_SECONDS_ENV_VAR: str = "SCENARIO_INTERRUPT_HOOK_SECONDS"


class InterruptedScenarioRun(NamedTuple):
    """Outcome of a scenario command interrupted through SIGINT."""

    returncode: int
    stdout: str
    output: str
    stop_seconds: float


_ENDLESS_SUM: str = "(SELECT SUM(big.n) FROM range(1000000000000) AS big(n)) * 0"
_FIXTURE_AMOUNTS: dict[bool, str] = {True: f"CAST(10 + {_ENDLESS_SUM} AS INTEGER)", False: "10"}
_MODEL_TOTALS: dict[bool, str] = {True: f"SUM(o.amount) + {_ENDLESS_SUM}", False: "SUM(o.amount)"}
_POST_HOOKS: dict[bool, str] = {True: ', post_hooks [python("pause_after_build")]', False: ""}
_HOOK_FILES: dict[bool, dict[str, str]] = {
    True: {
        "sql/hooks/python/slow_hooks.py": (
            "import os\n"
            "import time\n\n"
            "from sqlbuild.hooks import hook\n\n\n"
            "@hook\n"
            "def pause_after_build(ctx):\n"
            '    """Pause so an interrupt lands while scenarios run."""\n'
            f"    time.sleep(float(os.environ.get('{INTERRUPT_HOOK_SECONDS_ENV_VAR}', '0')))\n"
        )
    },
    False: {},
}


def build_interrupt_project_files(
    *, scenario_count: int, long_model: bool, long_fixture: bool, slow_hook: bool
) -> dict[str, str]:
    """Build scenarios whose model, fixture, or post-hook runs until interrupted."""

    scenario_sql: str = (
        "WITH\n"
        "__source__raw_orders AS (\n"
        f"  SELECT 1 AS id, {_FIXTURE_AMOUNTS[long_fixture]} AS amount\n"
        "),\n"
        "__expected__order_totals AS (\n"
        "  SELECT 10 AS total_amount\n"
        ")\n"
        "SELECT 1\n"
    )
    return {
        **_HOOK_FILES[slow_hook],
        "sqlbuild_project.toml": (
            'name = "scenario_interrupt"\n'
            'adapter = "duckdb"\n\n'
            "[connection]\n"
            'database = "scenario_interrupt.duckdb"\n\n'
            "[defaults]\n"
            'materialized = "table"\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_orders\n"
            "    description: Raw orders.\n"
            "    schema: main\n"
            "    table: raw_orders\n"
        ),
        "sql/models/order_totals.sql": (
            "MODEL (description 'Order totals.', materialized table, sql_analysis false"
            f"{_POST_HOOKS[slow_hook]});\n\n"
            f"SELECT {_MODEL_TOTALS[long_model]} AS total_amount "
            'FROM __source("raw_orders") AS o\n'
        ),
        **{
            f"tests/scenarios/slow_{index}.sql": (
                f"SCENARIO (description 'Slow scenario {index}.');\n\n{scenario_sql}"
            )
            for index in range(scenario_count)
        },
    }


def interrupt_scenario_run(
    *,
    project_dir: Path,
    args: tuple[str, ...],
    trigger: str,
    trigger_stream: str,
    interrupt_count: int,
    hook_seconds: float = 0.0,
    global_args: tuple[str, ...] = (),
) -> InterruptedScenarioRun:
    """Interrupt a scenario command once ``trigger`` is printed on ``trigger_stream``."""

    process: subprocess.Popen[str] = subprocess.Popen(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--no-color",
            *global_args,
            "--project-dir",
            str(project_dir),
            "scenario",
            *args,
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env={**os.environ, INTERRUPT_HOOK_SECONDS_ENV_VAR: str(hook_seconds)},
    )
    streams: dict[str, IO[str] | None] = {"stdout": process.stdout, "stderr": process.stderr}
    watched: IO[str] | None = streams[trigger_stream]
    assert watched is not None
    started: str = "".join(takewhile(lambda line: trigger not in line, watched))
    time.sleep(1.0)
    interrupted_at: float = time.monotonic()
    for _ in range(interrupt_count):
        process.send_signal(signal.SIGINT)
        time.sleep(0.5)
    stdout, stderr = process.communicate(timeout=120)
    return InterruptedScenarioRun(
        returncode=process.returncode,
        stdout=stdout,
        output=started + stdout + stderr,
        stop_seconds=time.monotonic() - interrupted_at,
    )


def scenario_relation_names_if_present(*, db_path: Path) -> tuple[str, ...]:
    """Return scenario-owned DuckDB relation names, or none when the database was never made."""

    return {True: list_scenario_relation_names, False: lambda **_: ()}[db_path.exists()](
        db_path=db_path
    )


COMPILE_REUSE_HIT_LINE: str = "Inputs unchanged; reused the previous compile"


def write_project_settings(*, project_dir: Path, base_toml: str, settings: str) -> None:
    """Rewrite the project file with a settings block appended to its base content."""

    _ = (project_dir / "sqlbuild_project.toml").write_text(base_toml + settings, encoding="utf-8")


def run_reusable_compile(*, project_dir: Path) -> subprocess.CompletedProcess[str]:
    """Compile in a fresh process with whole-project compile reuse enabled."""

    return subprocess.run(
        [
            str(Path(sys.executable).with_name("sqb")),
            "--project-dir",
            str(project_dir),
            "--no-color",
            "compile",
        ],
        capture_output=True,
        text=True,
        env={**os.environ, REUSE_DISABLE_ENV_VAR: "0"},
        check=False,
    )


_EXPECTED_COLUMNS_PROJECT_FILES: dict[str, str] = {
    "sqlbuild_project.toml": (
        'name = "scenario_expected_columns"\nadapter = "duckdb"\n\n'
        '[connection]\ndatabase = "warehouse.duckdb"\n'
    ),
    "sql/models/orders.sql": (
        'MODEL (description "Orders", materialized table);\n\n'
        "SELECT order_id, status\n"
        "FROM (VALUES ('o1', 'placed')) AS t(order_id, status)\n"
    ),
    "sql/models/order_flags.sql": (
        'MODEL (description "Orders with a flag", materialized table);\n\n'
        'WITH orders AS (SELECT * FROM __ref("orders"))\n\n'
        "SELECT order_id, status, status = 'cancelled' AS is_cancelled\n"
        "FROM orders\n"
    ),
}
_EXPECTED_COLUMNS_SCENARIO_PATH: str = "tests/scenarios/order_flags__expected.sql"
_EXPECTED_COLUMNS_DESCRIPTION: str = 'description "Order flags keep their status"'
_EXPECTED_COLUMNS_FIXTURE: str = (
    "WITH __ref__orders AS (\n  SELECT 'o1' AS order_id, 'placed' AS status\n),\n\n"
)


def build_expected_columns_scenario_project_files(
    *, expected_sql: str, header_options: str
) -> dict[str, str]:
    """Build an order-flags project whose scenario expects `expected_sql` for the model."""

    return {
        **_EXPECTED_COLUMNS_PROJECT_FILES,
        _EXPECTED_COLUMNS_SCENARIO_PATH: (
            f"SCENARIO ({_EXPECTED_COLUMNS_DESCRIPTION}{header_options});\n\n"
            f"{_EXPECTED_COLUMNS_FIXTURE}"
            f"__expected__order_flags AS (\n  {expected_sql}\n)\n"
        ),
    }


def selected_fields(result: dict[str, Any], expected: dict[str, object]) -> dict[str, object]:
    """Return the fields of `result` that `expected` names."""

    return {key: result.get(key) for key in expected}


def build_helper_scenario_project_files(*, helper_ctes: str, check_ctes: str) -> dict[str, str]:
    """Build an order-flags project whose scenario declares helpers ahead of its checks."""

    return {
        **_EXPECTED_COLUMNS_PROJECT_FILES,
        _EXPECTED_COLUMNS_SCENARIO_PATH: (
            f"SCENARIO ({_EXPECTED_COLUMNS_DESCRIPTION});\n\n"
            f"{_EXPECTED_COLUMNS_FIXTURE}{helper_ctes},\n\n{check_ctes}\n\nSELECT 1\n"
        ),
    }


_UNMOCKED_REP_SOURCES: tuple[str, ...] = tuple(f"raw_reps_{index}" for index in range(8))


def build_unmocked_input_scenario_project_files() -> dict[str, str]:
    """Build scenarios that mock one input of order_reps and leave a source-backed one real."""

    files: dict[str, str] = {
        "sqlbuild_project.toml": (
            'name = "unmocked_inputs"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "unmocked_inputs.duckdb"\n'
        ),
        "sql/sources/raw.yml": "sources:\n"
        + "".join(
            f"  - name: {name}\n    description: Test source {name}.\n"
            f"    schema: main\n    table: {name}\n"
            for name in ("raw_orders", *_UNMOCKED_REP_SOURCES)
        ),
        "sql/models/stg_orders.sql": (
            'MODEL (description "Test model stg_orders.");\n\n'
            'SELECT order_id, rep_id FROM __source("raw_orders")\n'
        ),
        "sql/models/stg_sales_reps.sql": (
            'MODEL (description "Test model stg_sales_reps.");\n\n'
            + "\nUNION ALL\n".join(
                f'SELECT rep_id, rep_name FROM __source("{name}")' for name in _UNMOCKED_REP_SOURCES
            )
            + "\n"
        ),
        "sql/models/order_reps.sql": (
            'MODEL (description "Test model order_reps.");\n\n'
            "SELECT o.order_id, r.rep_name\n"
            'FROM __ref("stg_orders") AS o\n'
            'JOIN __ref("stg_sales_reps") AS r ON o.rep_id = r.rep_id\n'
        ),
        "tests/scenarios/order_reps_ok.sql": (
            "SCENARIO (description 'Test scenario order_reps_ok.');\n\n"
            "WITH\n"
            "__ref__stg_orders AS (SELECT 1 AS order_id, 7 AS rep_id),\n"
            "__ref__stg_sales_reps AS (SELECT 7 AS rep_id, 'Ana' AS rep_name),\n"
            "__expected__order_reps AS (SELECT 1 AS order_id, 'Ana' AS rep_name)\n"
            "SELECT 1\n"
        ),
        "tests/scenarios/order_reps_unmocked.sql": (
            "SCENARIO (description 'Test scenario order_reps_unmocked.');\n\n"
            "WITH\n"
            "__ref__stg_orders AS (SELECT 1 AS order_id, 7 AS rep_id),\n"
            "__expected__order_reps AS (SELECT 1 AS order_id, 'Ana' AS rep_name)\n"
            "SELECT 1\n"
        ),
    }
    return files


def build_lambda_scenario_project_files() -> dict[str, str]:
    """Build a scenario whose model reads list items through lambdas beside a star CTE."""

    return {
        "sqlbuild_project.toml": (
            'name = "lambda_scenario"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "lambda_scenario.duckdb"\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_sessions\n    description: Test source raw_sessions.\n"
            "    schema: main\n    table: raw_sessions\n"
        ),
        "sql/models/sessions.sql": (
            "MODEL (description 'Test model sessions.');\n"
            'SELECT * FROM __source("raw_sessions")\n'
        ),
        "sql/models/carts.sql": (
            "MODEL (description 'Test model carts.');\n"
            "SELECT 1 AS session_id, [1, 2, 3] AS quantities\n"
        ),
        "sql/models/cart_totals.sql": (
            "MODEL (description 'Test model cart_totals.');\n"
            'WITH sess AS (SELECT * FROM __ref("sessions")),\n'
            'crt AS (SELECT c.session_id, c.quantities FROM __ref("carts") AS c)\n'
            "SELECT\n  s.session_id,\n"
            "  list_reduce(list_transform(c.quantities, lambda q: q * 2), lambda acc, x: acc + x)"
            " AS total,\n"
            "  len(list_filter(c.quantities, lambda i: i > 1)) AS big\n"
            "FROM sess AS s\nINNER JOIN crt AS c ON s.session_id = c.session_id\n"
            "WHERE len(list_filter(c.quantities, lambda w: w < 0)) = 0\n"
        ),
        "tests/scenarios/cart_totals_doubled.sql": (
            "SCENARIO (description 'Test scenario cart_totals_doubled.');\n"
            "WITH\n__ref__sessions AS (SELECT 1 AS session_id),\n"
            "__ref__carts AS (SELECT 1 AS session_id, [1, 2, 3] AS quantities),\n"
            "__expected__cart_totals AS (SELECT 1 AS session_id, 12 AS total, 2 AS big)\n"
            "SELECT 1\n"
        ),
    }


def build_contracted_star_empty_fixture_project_files() -> dict[str, str]:
    """Build a scenario that empties a contract-enforced model whose query selects a star."""

    return {
        "sqlbuild_project.toml": (
            'name = "contracted_star"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "contracted_star.duckdb"\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_customers\n    description: Test source raw_customers.\n"
            "    schema: main\n    table: raw_customers\n"
        ),
        "sql/models/customers.sql": (
            "MODEL (description 'Test model customers.', contract enforced,\n"
            "  columns (id (type INTEGER), name (type VARCHAR)));\n"
            'SELECT * FROM __source("raw_customers")\n'
        ),
        "sql/models/orders.sql": (
            "MODEL (description 'Test model orders.');\nSELECT 1 AS id, 7 AS customer_id\n"
        ),
        "sql/models/customer_orders.sql": (
            "MODEL (description 'Test model customer_orders.');\n"
            "SELECT o.id AS order_id, c.name AS customer_name\n"
            'FROM __ref("orders") AS o\nJOIN __ref("customers") AS c ON c.id = o.customer_id\n'
        ),
        "tests/scenarios/orders_without_customers.sql": (
            "SCENARIO (description 'Test scenario orders_without_customers.');\n"
            "WITH\n__ref__orders AS (SELECT 1 AS id, 7 AS customer_id),\n"
            "__ref__customers AS (SELECT * FROM __empty_fixture()),\n"
            "__expected__customer_orders AS (\n"
            "  SELECT CAST(NULL AS INTEGER) AS order_id, CAST(NULL AS VARCHAR) AS customer_name\n"
            "  WHERE FALSE\n"
            ")\n"
            "SELECT 1\n"
        ),
    }


def build_cursor_intrinsic_scenario_project_files() -> dict[str, str]:
    """Build a scenario over a non-microbatch incremental model that reads cursor intrinsics."""

    return {
        "sqlbuild_project.toml": (
            'name = "cursor_scenario"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "cursor_scenario.duckdb"\n'
        ),
        "sql/models/orders.sql": (
            "MODEL (description 'Test model orders.');\n"
            "SELECT 1 AS order_id, TIMESTAMP '2026-01-02 10:00:00' AS ordered_at\n"
        ),
        "sql/models/hourly_orders.sql": (
            "MODEL (\n  description 'Test model hourly_orders.',\n  materialized incremental,\n"
            "  incremental_strategy delete_insert,\n  cursor ordered_at,\n"
            "  cursor_type timestamp,\n  cursor_grain hour,\n  cursor_inputs (orders ordered_at),\n"
            ");\n"
            'SELECT o.order_id, o.ordered_at FROM __ref("orders") AS o\n'
            "WHERE o.ordered_at >= __cursor_start() AND o.ordered_at < __cursor_end()\n"
        ),
        "tests/scenarios/hourly_orders_window.sql": (
            "SCENARIO (description 'Test scenario hourly_orders_window.');\n"
            "WITH\n__ref__orders AS (\n"
            "  SELECT 1 AS order_id, TIMESTAMP '2026-01-02 10:00:00' AS ordered_at\n),\n"
            "__expected__hourly_orders AS (\n"
            "  SELECT 1 AS order_id, TIMESTAMP '2026-01-02 10:00:00' AS ordered_at\n)\n"
            "SELECT 1\n"
        ),
    }


def build_connect_by_scenario_project_files() -> dict[str, str]:
    """Build a Snowflake scenario whose model walks a hierarchy beside a star CTE."""

    return {
        "sqlbuild_project.toml": (
            'name = "connect_by_scenario"\nadapter = "snowflake"\ndefault_target = "dev"\n\n'
            '[targets.dev]\ndatabase = "warehouse"\nschema = "analytics"\n\n'
            "[scopes]\nenforce_placement = false\n"
        ),
        "sql/models/categories.sql": (
            "MODEL (description 'Test model categories.');\n"
            "SELECT CAST(1 AS INTEGER) AS category_id, CAST(NULL AS INTEGER) AS parent_id,\n"
            "  CAST('root' AS VARCHAR) AS name\n"
        ),
        "sql/models/category_paths.sql": (
            "MODEL (description 'Test model category_paths.');\n"
            'WITH categories AS (SELECT * FROM __ref("categories")),\n'
            "tree AS (\n"
            "  SELECT c.category_id, LEVEL AS depth, SYS_CONNECT_BY_PATH(c.name, '/') AS path\n"
            "  FROM categories AS c\n"
            "  START WITH c.parent_id IS NULL\n"
            "  CONNECT BY PRIOR c.category_id = c.parent_id\n"
            ")\n"
            "SELECT category_id, depth, path FROM tree\n"
        ),
        "tests/scenarios/category_paths_walk.sql": (
            "SCENARIO (description 'Test scenario category_paths_walk.');\n"
            "WITH\n__ref__categories AS (\n"
            "  SELECT 1 AS category_id, CAST(NULL AS INTEGER) AS parent_id, 'root' AS name\n),\n"
            "__expected__category_paths AS (SELECT 1 AS category_id, 1 AS depth, '/root' AS path)\n"
            "SELECT 1\n"
        ),
    }


def build_local_variant_scenario_project_files(
    *,
    output: str = "o.payload IS NOT NULL AS has_payload",
    expected: str = "TRUE AS has_payload",
    fixture: str = '\'{"qty": 2, "tags": ["a"]}\'::JSON::VARIANT',
) -> dict[str, str]:
    """Build an in-memory DuckDB scenario whose source fixture holds a VARIANT column."""

    return {
        "sqlbuild_project.toml": (
            'name = "local_variant"\nadapter = "duckdb"\n\n[connection]\ndatabase = ":memory:"\n\n'
            "[scopes]\nenforce_placement = false\n"
        ),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
            "    schema: main\n    table: raw_orders\n    columns:\n"
            "      - {name: order_id, type: INTEGER}\n      - {name: payload, type: VARIANT}\n"
        ),
        "sql/models/stg_orders.sql": (
            "MODEL (description 'Test model stg_orders.');\n"
            f"SELECT o.order_id, {output}\n"
            'FROM __source("raw_orders") AS o\n'
        ),
        "tests/scenarios/orders__keep_payload.sql": (
            "SCENARIO (description 'Test scenario orders__keep_payload.');\n"
            "WITH\n"
            "__source__raw_orders AS (\n"
            f"  SELECT 1 AS order_id,\n  {fixture} AS payload\n),\n"
            f"__expected__stg_orders AS (SELECT 1 AS order_id, {expected})\n"
            "SELECT 1\n"
        ),
    }


def build_snowflake_variant_scenario_project_files(
    *, fixture_payload_text: str, expected_payload_json: str
) -> dict[str, str]:
    """Build an offline Snowflake project whose scenario compares a VARIANT with PARSE_JSON."""

    return {
        "sqlbuild_project.toml": build_offline_snowflake_project_toml(),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
            "    schema: main\n    table: raw_orders\n    columns:\n"
            '      - {name: order_id, type: "NUMBER(38,0)"}\n'
            "      - {name: status, type: VARCHAR}\n"
            "      - {name: payload, type: VARIANT}\n"
        ),
        "sql/models/stg_payloads.sql": (
            'MODEL (description "Order payloads.");\n'
            'SELECT order_id, payload FROM __source("raw_orders")\n'
        ),
        "tests/scenarios/payloads__variant_compare.sql": (
            "SCENARIO (description 'Payload VARIANT values compare equal locally.');\n"
            "WITH\n"
            "__source__raw_orders AS (SELECT 1 AS order_id, 'a' AS status, "
            f"PARSE_JSON('{fixture_payload_text}') AS payload),\n"
            "__expected__stg_payloads AS (SELECT 1 AS order_id, "
            f"PARSE_JSON('{expected_payload_json}') AS payload)\n"
            "SELECT 1\n"
        ),
    }


DUCKDB_CONTRACT_PROJECT_TOML: str = (
    'name = "scenario_demo"\nadapter = "duckdb"\n\n[connection]\n'
    'database = "scenario_demo.duckdb"\n\n[defaults]\nmaterialized = "table"\n'
)


def build_contract_scenario_project_files(
    *, project_toml: str, columns: str, select: str, materialized: str, extra_column: str
) -> dict[str, str]:
    """Build a project whose enforced-contract model replays in a local scenario."""

    return {
        "sqlbuild_project.toml": project_toml,
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_values\n    description: Raw values.\n"
            "    schema: main\n    table: raw_values\n    columns:\n"
            "      - {name: k, type: VARCHAR}\n"
            "      - {name: v, type: VARCHAR}\n"
        ),
        "sql/models/value_counts.sql": (
            "MODEL (\n  description 'Distinct values per key.',\n  contract enforced,\n"
            f"  materialized {materialized},\n  columns ({columns}),\n);\n\n"
            "WITH s AS (\n"
            '  SELECT k, COUNT(DISTINCT v) AS n FROM __source("raw_values") GROUP BY k\n'
            ")\n"
            f"SELECT {select}\n"
        ),
        "tests/scenarios/value_counts__per_key.sql": (
            "SCENARIO (description 'One key with two distinct values.');\n"
            "WITH\n"
            "__source__raw_values AS (SELECT 'a' AS k, 'x' AS v UNION ALL SELECT 'a', 'y'),\n"
            f"__expected__value_counts AS (SELECT 'a' AS k, 2 AS n, 2 AS {extra_column})\n"
            "SELECT 1\n"
        ),
    }


def build_snowflake_ref_fixture_type_project_files(
    *, contract_type: str, values: tuple[str, str]
) -> dict[str, str]:
    """Build an offline Snowflake project whose ref fixture fills a typed contract column."""

    return {
        "sqlbuild_project.toml": build_offline_snowflake_project_toml(),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_years\n    description: Raw years.\n"
            "    schema: main\n    table: raw_years\n    columns:\n"
            "      - {name: k, type: VARCHAR}\n"
            f'      - {{name: y, type: "{contract_type}"}}\n'
        ),
        "sql/models/up.sql": (
            "MODEL (\n  description 'Years per key.',\n  contract enforced,\n"
            f"  columns (k (type VARCHAR), y (type {contract_type})),\n);\n\n"
            'SELECT k, y FROM __source("raw_years")\n'
        ),
        "sql/models/down.sql": (
            "MODEL (description 'Keys whose years overlap another key.');\n\n"
            'WITH p AS (SELECT k, MIN(y) AS lo, MAX(y) AS hi FROM __ref("up") GROUP BY k)\n'
            "SELECT a.k FROM p AS a JOIN p AS b ON a.k <> b.k AND a.lo = b.hi + 3\n"
        ),
        "tests/scenarios/down__no_years.sql": (
            "SCENARIO (description 'Keys without years overlap nothing.');\n"
            "WITH\n"
            "__ref__up AS (\n"
            f"  SELECT 'a' AS k, {values[0]} AS y\n"
            f"  UNION ALL SELECT 'b', {values[1]}\n"
            "),\n"
            "__expected__down AS (SELECT k FROM (SELECT 'x' AS k) WHERE FALSE)\n"
            "SELECT 1\n"
        ),
    }


SNOWFLAKE_ORDER_IDS_FIXTURE_SQL: str = "SELECT 1 AS order_id"


def build_snowflake_lambda_scenario_project_files() -> dict[str, str]:
    """Build an offline Snowflake project whose model filters an array with an arrow lambda."""

    return {
        "sqlbuild_project.toml": build_offline_snowflake_project_toml(),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
            "    schema: main\n    table: raw_orders\n    columns:\n"
            '      - {name: order_id, type: "NUMBER(38,0)"}\n'
        ),
        "sql/models/order_quantities.sql": (
            'MODEL (description "Quantities above each order id.");\n'
            "SELECT order_id,\n"
            "  FILTER(ARRAY_CONSTRUCT(1, 2, 3), x -> x::NUMBER > order_id) AS big_quantities\n"
            'FROM __source("raw_orders")\n'
        ),
        "tests/scenarios/order_quantities__lambda.sql": (
            "SCENARIO (description 'An arrow lambda replays locally.');\n"
            "WITH\n"
            f"__source__raw_orders AS ({SNOWFLAKE_ORDER_IDS_FIXTURE_SQL}),\n"
            "__expected__order_quantities AS (\n"
            "  SELECT 1 AS order_id, ARRAY_CONSTRUCT(2, 3) AS big_quantities\n"
            ")\n"
            "SELECT 1\n"
        ),
    }


SNOWFLAKE_TWO_ORDER_IDS_FIXTURE_SQL: str = "SELECT 1 AS order_id UNION ALL SELECT 2"


def build_snowflake_fixture_conversion_project_files() -> dict[str, str]:
    """An offline Snowflake project: a literal-fixture scenario and one reading a table."""

    return {
        "sqlbuild_project.toml": build_offline_snowflake_project_toml(),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
            "    schema: main\n    table: raw_orders\n    columns:\n"
            '      - {name: order_id, type: "NUMBER(38,0)"}\n'
            "      - {name: payload, type: VARIANT}\n"
        ),
        "sql/models/order_statuses.sql": (
            'MODEL (description "Each order\'s status.");\n'
            "SELECT order_id, payload:status::VARCHAR AS status\n"
            'FROM __source("raw_orders")\n'
        ),
        "tests/scenarios/order_statuses__literal.sql": (
            "SCENARIO (description 'Literal fixtures run locally.');\n"
            "WITH\n"
            "__source__raw_orders AS (\n"
            '  SELECT 1 AS order_id, PARSE_JSON(\'{"status": "open"}\') AS payload\n'
            "),\n"
            "__expected__order_statuses AS (SELECT 1 AS order_id, 'open' AS status)\n"
            "SELECT 1\n"
        ),
        "tests/scenarios/order_statuses__warehouse_fixture.sql": (
            "SCENARIO (description 'A fixture that reads a warehouse table.');\n"
            "WITH\n"
            "__source__raw_orders AS (\n"
            "  SELECT order_id, payload FROM analytics.archive.orders WHERE order_id = 1\n"
            "),\n"
            "__expected__order_statuses AS (SELECT 1 AS order_id, 'open' AS status)\n"
            "SELECT 1\n"
        ),
        "tests/scenarios/order_statuses__guarded_fixture.sql": (
            "SCENARIO (description 'A fixture whose JSON DuckDB may read differently.');\n"
            "WITH\n"
            "__source__raw_orders AS (\n"
            "  SELECT v.order_id, PARSE_JSON(v.payload) AS payload\n"
            '  FROM VALUES (1, \'{"status": "open", "amount": -0.0}\')'
            " AS v(order_id, payload)\n"
            "),\n"
            "__expected__order_statuses AS (SELECT 1 AS order_id, 'open' AS status)\n"
            "SELECT 1\n"
        ),
    }


def build_duckdb_fixture_conversion_project_files() -> dict[str, str]:
    """A DuckDB project: a literal-fixture scenario and one reading a warehouse table."""

    return {
        "sqlbuild_project.toml": (
            'name = "fixture_conversion"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "fixture_conversion.duckdb"\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
            "    schema: main\n    table: raw_orders\n"
        ),
        "sql/models/order_totals.sql": (
            'MODEL (description "Total order amount.");\n'
            'SELECT SUM(amount) AS total_amount FROM __source("raw_orders")\n'
        ),
        "tests/scenarios/order_totals__literal.sql": (
            "SCENARIO (description 'Literal fixtures run locally.');\n"
            "WITH\n"
            "__source__raw_orders AS (SELECT 1 AS order_id, 15 AS amount),\n"
            "__expected__order_totals AS (SELECT 15 AS total_amount)\n"
            "SELECT 1\n"
        ),
        "tests/scenarios/order_totals__warehouse_fixture.sql": (
            "SCENARIO (description 'A fixture that reads a warehouse table.');\n"
            "WITH\n"
            "__source__raw_orders AS (SELECT order_id, amount FROM main.archived_orders),\n"
            "__expected__order_totals AS (SELECT 15 AS total_amount)\n"
            "SELECT 1\n"
        ),
    }


def build_snowflake_guarded_scenario_project_files() -> dict[str, str]:
    """An offline Snowflake project whose model's SQLBabel guard raises on its fixture rows."""

    return {
        **build_snowflake_lambda_scenario_project_files(),
        "sql/models/order_id_lists.sql": (
            'MODEL (description "Every order id.");\n'
            "SELECT ARRAY_AGG(order_id) AS order_ids\n"
            'FROM __source("raw_orders")\n'
        ),
        "tests/scenarios/order_id_lists__guarded.sql": (
            "SCENARIO (description 'ARRAY_AGG of several rows raises its guard locally.');\n"
            "WITH\n"
            f"__source__raw_orders AS ({SNOWFLAKE_TWO_ORDER_IDS_FIXTURE_SQL}),\n"
            "__expected__order_id_lists AS (SELECT ARRAY_CONSTRUCT(1, 2) AS order_ids)\n"
            "SELECT 1\n"
        ),
    }


def _snowflake_macro(*, arguments: str, returns: str, body: str) -> str:
    return (
        'MACRO (\n  description "Synthetic macro.",\n'
        f"  arguments ({arguments}),\n  returns {returns},\n);\n\n{body}\n"
    )


def _snowflake_order_scenario(*, name: str, model: str, expected: str) -> str:
    return (
        f"SCENARIO (description 'Scenario {name}.');\nWITH\n"
        f"__source__raw_orders AS ({SNOWFLAKE_ORDER_IDS_FIXTURE_SQL}),\n"
        f"__expected__{model} AS (SELECT {expected})\nSELECT 1\n"
    )


def build_snowflake_macro_scenario_project_files() -> dict[str, str]:
    """An offline Snowflake project whose macros use RLIKE, a VARIANT path, NUMBER and HASH."""

    macros: str = "sql/models/orders/_sqlbuild/_macros/sql"
    return {
        "sqlbuild_project.toml": build_offline_snowflake_project_toml(),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
            "    schema: main\n    table: raw_orders\n    columns:\n"
            '      - {name: order_id, type: "NUMBER(38,0)"}\n'
        ),
        f"{macros}/is_placeholder.sql": _snowflake_macro(
            arguments="name VARCHAR",
            returns="BOOLEAN",
            body="COALESCE(UPPER(@name) RLIKE 'UNKNOWN|N/A', FALSE)",
        ),
        f"{macros}/payload_status.sql": _snowflake_macro(
            arguments="payload VARIANT", returns="VARCHAR", body="@payload:status::VARCHAR"
        ),
        f"{macros}/order_rank.sql": _snowflake_macro(
            arguments="order_id NUMBER", returns="NUMBER", body="CAST(@order_id AS INTEGER)"
        ),
        f"{macros}/order_fingerprint.sql": _snowflake_macro(
            arguments="order_id NUMBER", returns="NUMBER", body="HASH(@order_id)"
        ),
        "sql/models/orders/order_ids.sql": (
            'MODEL (description "Every order id.");\nSELECT order_id FROM __source("raw_orders")\n'
        ),
        "sql/models/orders/order_flags.sql": (
            'MODEL (description "Order flags from Snowflake-only macros.");\n'
            "SELECT order_id,\n"
            "  @sql.is_placeholder('UNKNOWN') AS is_placeholder,\n"
            "  @sql.payload_status(OBJECT_CONSTRUCT('status', 'open')) AS status,\n"
            "  @sql.order_rank(order_id) AS order_rank\n"
            'FROM __source("raw_orders")\n'
        ),
        "sql/models/orders/order_fingerprints.sql": (
            'MODEL (description "Order fingerprints.");\n'
            "SELECT order_id, @sql.order_fingerprint(order_id) AS fingerprint\n"
            'FROM __source("raw_orders")\n'
        ),
        "tests/scenarios/order_ids__plain.sql": _snowflake_order_scenario(
            name="order_ids__plain", model="order_ids", expected="1 AS order_id"
        ),
        "tests/scenarios/order_flags__macros.sql": _snowflake_order_scenario(
            name="order_flags__macros",
            model="order_flags",
            expected="1 AS order_id, TRUE AS is_placeholder, 'open' AS status, 1 AS order_rank",
        ),
        "tests/scenarios/order_fingerprints__hash.sql": _snowflake_order_scenario(
            name="order_fingerprints__hash",
            model="order_fingerprints",
            expected="1 AS order_id, 0 AS fingerprint",
        ),
    }


def prepare_snowflake_macro_scenario_project(*, tmp_path: Path) -> Path:
    """Write the Snowflake macro project."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="snowflake_macro_scenarios",
        repo_files=build_snowflake_macro_scenario_project_files(),
    )


def scenario_result_rows(*, output: str, name: str) -> list[tuple[str, str]]:
    """The status and run-on place of each result row of scenario `name` in `output`."""

    return re.findall(
        rf"^\s*\d+/\d+\s+scenario\s+{re.escape(name)}\s+(\S+)\s+(\S+)", output, flags=re.MULTILINE
    )


def build_snowflake_seed_scenario_project_files() -> dict[str, str]:
    """An offline Snowflake project whose scenarios read seeds from their CSV files.

    `currencies` has a declared type for each column: a scenario that doesn't mock it reads the
    file's rows with those types. `depots` has a GEOGRAPHY column, which SQLBabel can't load into
    DuckDB, and `rates` has a rate that isn't a number.
    """

    order_columns: str = (
        "o.order_id, o.amount * c.rate AS amount_usd, c.valid_from, c.active, c.note"
    )
    orders_fixture: str = (
        "__source__raw_orders AS (\n"
        "  SELECT 1 AS order_id, 'GBP' AS currency, 10.00::NUMBER(10,2) AS amount\n"
        "  UNION ALL SELECT 2, 'EUR', 100.00\n"
        ")"
    )
    return {
        "sqlbuild_project.toml": build_offline_snowflake_project_toml(),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
            "    schema: main\n    table: raw_orders\n    columns:\n"
            '      - {name: order_id, type: "NUMBER(38,0)"}\n'
            "      - {name: currency, type: VARCHAR}\n"
            '      - {name: amount, type: "NUMBER(10,2)"}\n'
        ),
        "sql/seeds/currencies.csv": (
            "code,rate,valid_from,active,note\n"
            "EUR,1.0850,2026-01-01,true,\n"
            "GBP,1.2700,2026-02-01,false,NA\n"
        ),
        "sql/seeds/currencies.yml": (
            "seeds:\n  - name: currencies\n    description: Exchange rates.\n    columns:\n"
            "      - {name: code, type: VARCHAR}\n"
            '      - {name: rate, type: "NUMBER(10,4)"}\n'
            "      - {name: valid_from, type: DATE}\n"
            "      - {name: active, type: BOOLEAN}\n"
            "      - {name: note, type: VARCHAR}\n"
        ),
        "sql/seeds/depots.csv": "depot,location\nGBP,POINT(1 2)\n",
        "sql/seeds/depots.yml": (
            "seeds:\n  - name: depots\n    description: Depot locations.\n    columns:\n"
            "      - {name: depot, type: VARCHAR}\n"
            "      - {name: location, type: GEOGRAPHY}\n"
        ),
        "sql/seeds/rates.csv": "code,rate\nGBP,not a number\n",
        "sql/seeds/rates.yml": (
            "seeds:\n  - name: rates\n    description: Rates with a broken value.\n"
            "    columns:\n"
            "      - {name: code, type: VARCHAR}\n"
            '      - {name: rate, type: "NUMBER(10,4)"}\n'
        ),
        "sql/models/order_amounts.sql": (
            'MODEL (description "Orders in USD.");\n'
            f"SELECT {order_columns}\n"
            'FROM __source("raw_orders") AS o\n'
            'JOIN __seed("currencies") AS c ON c.code = o.currency\n'
        ),
        "sql/models/order_depots.sql": (
            'MODEL (description "Orders by depot.");\n'
            "SELECT o.order_id, d.depot\n"
            'FROM __source("raw_orders") AS o\n'
            'JOIN __seed("depots") AS d ON d.depot = o.currency\n'
        ),
        "sql/models/order_rates.sql": (
            'MODEL (description "Orders with a rate.");\n'
            "SELECT o.order_id, r.rate\n"
            'FROM __source("raw_orders") AS o\n'
            'JOIN __seed("rates") AS r ON r.code = o.currency\n'
        ),
        # The file's rows, typed: GBP's rate is a NUMBER, its date a DATE, `false` is FALSE and
        # `NA` stays text; EUR's empty note is NULL, as `sqb seed` loads it on the warehouse.
        "tests/scenarios/order_amounts__seed_file.sql": (
            "SCENARIO (description 'The currencies seed loads from its file.');\n"
            f"WITH\n{orders_fixture},\n"
            "__expected__order_amounts AS (\n"
            "  SELECT 1 AS order_id, 12.700000::NUMBER(21,6) AS amount_usd,\n"
            "    '2026-02-01'::DATE AS valid_from, FALSE AS active, 'NA' AS note\n"
            "  UNION ALL SELECT 2, 108.500000, '2026-01-01'::DATE, TRUE, NULL\n"
            ")\nSELECT 1\n"
        ),
        "tests/scenarios/order_amounts__seed_fixture.sql": (
            "SCENARIO (description 'A seed fixture overrides the file.');\n"
            f"WITH\n{orders_fixture},\n"
            "__seed__currencies AS (\n"
            "  SELECT 'GBP' AS code, 2.0::NUMBER(10,4) AS rate, '2026-03-01'::DATE AS valid_from,\n"
            "    TRUE AS active, NULL::VARCHAR AS note\n"
            "),\n"
            "__expected__order_amounts AS (\n"
            "  SELECT 1 AS order_id, 20.000000::NUMBER(21,6) AS amount_usd,\n"
            "    '2026-03-01'::DATE AS valid_from, TRUE AS active, NULL::VARCHAR AS note\n"
            ")\nSELECT 1\n"
        ),
        "tests/scenarios/order_depots__geography.sql": (
            "SCENARIO (description 'The depots seed has a GEOGRAPHY column.');\n"
            f"WITH\n{orders_fixture},\n"
            "__expected__order_depots AS (SELECT 1 AS order_id, 'GBP' AS depot)\nSELECT 1\n"
        ),
        "tests/scenarios/order_rates__broken_value.sql": (
            "SCENARIO (description 'The rates seed has a rate that is not a number.');\n"
            f"WITH\n{orders_fixture},\n"
            "__expected__order_rates AS (SELECT 1 AS order_id, 1.0::NUMBER(10,4) AS rate)\n"
            "SELECT 1\n"
        ),
    }


# Installed as `sitecustomize`, so every Python process sqb starts logs and blocks each host lookup
# and socket connection before it reaches the network.
_NETWORK_TRIPWIRE: str = """\
import os
import socket


def _blocked(kind):
    def block(*args, **kwargs):
        with open(os.environ["SQB_TEST_NETWORK_LOG"], "a", encoding="utf-8") as log:
            log.write(f"{kind} {args!r}\\n")
        raise OSError(f"network {kind} blocked by the test")

    return block


socket.getaddrinfo = _blocked("lookup")
socket.socket.connect = _blocked("connect")
"""


class OfflineRun(NamedTuple):
    """An sqb command run with the network blocked, and every network attempt it made."""

    result: subprocess.CompletedProcess[str]
    network_attempts: list[str]


def run_sqb_offline(*, command: tuple[str, ...], project_dir: Path, tmp_path: Path) -> OfflineRun:
    """Run sqb with each host lookup and socket connection logged and refused."""

    hook: Path = tmp_path / "network_tripwire"
    hook.mkdir()
    _ = (hook / "sitecustomize.py").write_text(_NETWORK_TRIPWIRE, encoding="utf-8")
    log: Path = tmp_path / "network_attempts.log"
    log.touch()
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=command,
        project_dir=project_dir,
        env={
            "PYTHONPATH": os.pathsep.join(filter(None, (str(hook), os.environ.get("PYTHONPATH")))),
            "SQB_TEST_NETWORK_LOG": str(log),
        },
    )
    return OfflineRun(
        result=result,
        network_attempts=log.read_text(encoding="utf-8").splitlines(),
    )


_CURSOR_WINDOW_MODEL: str = """\
MODEL (
  description 'Daily order totals.',
  materialized incremental,
  incremental_strategy delete_insert,
  incremental_mode microbatch,
  microbatch_strategy watermark,
  cursor_watermark_mode all,
  cursor order_day,
  cursor_type timestamp,
  cursor_grain day,{cursor_start}
  batch_size 7d,
  lookback 1d,
  cursor_inputs (
    orders (column ordered_at, roles [filter, watermark]),
  ),
);
SELECT DATE_TRUNC('day', o.ordered_at) AS order_day, COUNT(*) AS orders, SUM(o.amount) AS amount
FROM __ref("orders") AS o
GROUP BY DATE_TRUNC('day', o.ordered_at)
"""

# `{ts}` is the dialect's timestamp type.
_CURSOR_WINDOW_SCENARIOS: dict[str, str] = {
    "orders__empty": """\
SCENARIO (description 'An empty input builds no days.');
WITH
__ref__orders AS (
  SELECT 1 AS order_id, NULL::{ts} AS ordered_at, 1 AS amount WHERE FALSE
),
__expected__daily_orders AS (
  SELECT NULL::{ts} AS order_day, 1 AS orders, 1 AS amount WHERE FALSE
)
SELECT 1
""",
    # The window starts on the first fixture day, so 2026-01-08 opens the second weekly batch.
    "orders__batch_boundaries": """\
SCENARIO (description 'Rows on the first and last days and on day and batch edges count once.');
WITH
__ref__orders AS (
  SELECT 1 AS order_id, '2026-01-01 23:59:59.999'::{ts} AS ordered_at, 1 AS amount
  UNION ALL SELECT 2, '2026-01-02 00:00:00'::{ts}, 10
  UNION ALL SELECT 3, '2026-01-08 00:00:00'::{ts}, 100
  UNION ALL SELECT 4, '2026-01-08 23:59:59'::{ts}, 1000
  UNION ALL SELECT 5, '2026-01-20 12:00:00'::{ts}, 10000
),
__expected__daily_orders AS (
  SELECT '2026-01-01'::{ts} AS order_day, 1 AS orders, 1 AS amount
  UNION ALL SELECT '2026-01-02'::{ts}, 1, 10
  UNION ALL SELECT '2026-01-08'::{ts}, 2, 1100
  UNION ALL SELECT '2026-01-20'::{ts}, 1, 10000
)
SELECT 1
""",
    "orders__from_cursor_start": """\
SCENARIO (description 'Rows before the declared cursor_start stay out.');
WITH
__ref__orders AS (
  SELECT 1 AS order_id, '2026-01-01 23:59:59.999'::{ts} AS ordered_at, 1 AS amount
  UNION ALL SELECT 2, '2026-01-02 00:00:00'::{ts}, 10
  UNION ALL SELECT 3, '2026-01-03 08:00:00'::{ts}, 100
),
__expected__daily_orders_from_second AS (
  SELECT '2026-01-02'::{ts} AS order_day, 1 AS orders, 10 AS amount
  UNION ALL SELECT '2026-01-03'::{ts}, 1, 100
)
SELECT 1
""",
    # The window ends the day after the row, which a DuckDB timestamp cannot hold.
    "orders__after_duckdb_range": """\
SCENARIO (description 'A row on the last day a DuckDB timestamp holds.');
WITH
__ref__orders AS (
  SELECT 1 AS order_id, '2262-04-10 12:00:00'::{ts} AS ordered_at, 1 AS amount
),
__expected__daily_orders AS (
  SELECT '2262-04-10'::{ts} AS order_day, 1 AS orders, 1 AS amount
)
SELECT 1
""",
    # The plan binds this first build to its whole window; the inputs it reads change nothing.
    "order_status__far_apart_loads": """\
SCENARIO (description 'Orders loaded centuries apart all land in the first build.');
WITH
__ref__orders AS (
  SELECT 1 AS order_id, '1900-01-01 00:00:00'::{ts} AS ordered_at, 1 AS amount
  UNION ALL SELECT 2, '2026-01-02 00:00:00'::{ts}, 10
  UNION ALL SELECT 3, '2999-12-31 00:00:00'::{ts}, 100
),
__expected__order_status AS (
  SELECT 1 AS order_id, '1900-01-01 00:00:00'::{ts} AS ordered_at, 1 AS amount
  UNION ALL SELECT 2, '2026-01-02 00:00:00'::{ts}, 10
  UNION ALL SELECT 3, '2999-12-31 00:00:00'::{ts}, 100
)
SELECT 1
""",
    # A third of 10 differs from its declared two-decimal value unless the column type holds.
    "order_totals__declared_type": """\
SCENARIO (description 'Totals take the declared decimal type.');
WITH
__ref__orders AS (
  SELECT 1 AS order_id, '2026-01-05 00:00:00'::{ts} AS ordered_at, 10 AS amount
),
__expected__order_totals AS (
  SELECT '2026-01-05'::{ts} AS order_day, CAST(3.33 AS DECIMAL(18,2)) AS total
)
SELECT 1
""",
    "order_status__empty": """\
SCENARIO (description 'An empty input builds no orders.');
WITH
__ref__orders AS (
  SELECT 1 AS order_id, NULL::{ts} AS ordered_at, 1 AS amount WHERE FALSE
),
__expected__order_status AS (
  SELECT 1 AS order_id, NULL::{ts} AS ordered_at, 1 AS amount WHERE FALSE
)
SELECT 1
""",
}

_CURSOR_WINDOW_TYPED_MODEL: str = """\
MODEL (
  description 'Daily totals with a declared decimal total.',
  materialized incremental,
  incremental_strategy delete_insert,
  incremental_mode microbatch,
  microbatch_strategy watermark,
  cursor_watermark_mode all,
  cursor order_day,
  cursor_type timestamp,
  cursor_grain day,
  batch_size 7d,
  cursor_inputs (
    orders (column ordered_at, roles [filter, watermark]),
  ),
  columns (order_day (type {ts}), total (type DECIMAL(18,2))),
);
SELECT DATE_TRUNC('day', o.ordered_at) AS order_day, SUM(o.amount) / 3 AS total
FROM __ref("orders") AS o
GROUP BY DATE_TRUNC('day', o.ordered_at)
"""

_CURSOR_MERGE_MODEL: str = """\
MODEL (
  description 'Each order loaded in the window, merged by order.',
  materialized incremental,
  incremental_strategy merge,
  unique_key [order_id],
  cursor ordered_at,
  cursor_type timestamp,
  cursor_grain second,
  cursor_inputs (
    orders ordered_at,
  ),
);
SELECT o.order_id, o.ordered_at, o.amount
FROM __ref("orders") AS o
WHERE o.ordered_at >= __cursor_start() AND o.ordered_at < __cursor_end()
"""


def build_cursor_window_project_files(*, project_toml: str, timestamp_type: str) -> dict[str, str]:
    """Microbatch models whose first-build window comes from their fixtures, and a merge model."""

    return {
        "sqlbuild_project.toml": project_toml,
        "sql/models/orders.sql": (
            "MODEL (description 'Orders.');\n"
            f"SELECT 1 AS order_id, '2026-01-02 10:00:00'::{timestamp_type} AS ordered_at,"
            " 5 AS amount\n"
        ),
        "sql/models/daily_orders.sql": _CURSOR_WINDOW_MODEL.format(cursor_start=""),
        "sql/models/daily_orders_from_second.sql": _CURSOR_WINDOW_MODEL.format(
            cursor_start="\n  cursor_start '2026-01-02',"
        ),
        "sql/models/order_totals.sql": _CURSOR_WINDOW_TYPED_MODEL.replace("{ts}", timestamp_type),
        "sql/models/order_status.sql": _CURSOR_MERGE_MODEL,
        **{
            f"tests/scenarios/{name}.sql": scenario.replace("{ts}", timestamp_type)
            for name, scenario in _CURSOR_WINDOW_SCENARIOS.items()
        },
    }


def build_cursor_window_snowflake_toml() -> str:
    """The offline Snowflake config with a password, so the connector tries the network."""

    return build_offline_snowflake_project_toml().replace(
        'warehouse = "compute"\n', 'warehouse = "compute"\npassword = "example"\n'
    )
