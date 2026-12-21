"""E2E coverage for model sinks, which `sqb compile` checks on every target that delivers them."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.compile._test_types import (
    ModelSinkCompileTestCase,
    ModelSinkSinceTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.compile.helpers import (
    model_sink_files,
    snowflake_sink,
)
from tests.e2e.src.sqlbuild.cli.commands.main.test.helpers import commit_project_on_main
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import prepare_inline_project, run_sqb

_PROJECT: str = (
    'name = "model_sinks"\nadapter = "duckdb"\ndefault_target = "prod"\n\n'
    '[connections.clickhouse_prod]\nkind = "clickhouse"\nhost = "serving.example.com"\n'
    'user = "loader"\n\n'
    '[targets.prod]\nschema = "prod"\n\n[targets.ci]\nschema = "ci"\n'
)
_SERVING_PROD: str = (
    '\n[targets.prod.sinks.serving]\nconnection = "clickhouse_prod"\nloader_schema = "default"\n'
)
_SERVING_OFF_ON_CI: str = "\n[targets.ci.sinks.serving]\nenabled = false\n"
_SUMMARY: str = (
    'MODEL (\n  description "One row per customer",\n  materialized table,\n'
    "  sinks ((to serving, table orders_summary, write_strategy replace)),\n);\n\n"
    "SELECT 1 AS customer_id, 2 AS orders\n"
)
_SUMMARY_FILE: str = "sql/models/orders_summary.sql"
_SUMMARY_TO_SERVING_AND_MIRROR: str = _SUMMARY.replace(
    "write_strategy replace)",
    "write_strategy replace),\n    (to mirror, table orders_summary, write_strategy replace)",
)
_HOME: str = str(Path.home())
"""The home directory `sqb` expands a DuckDB file under `~` from: this process's, which it inherits."""
_TWO_DUCKDB_FILES: str = (
    '\n[connections.archive]\nkind = "duckdb"\ndatabase = "archive.duckdb"\n'
    '\n[connections.archive_copy]\nkind = "duckdb"\ndatabase = "{copy}"\n'
)
_SNOWFLAKE: str = (
    '\n[connections.snow_prod]\nkind = "snowflake"\naccount = "acme"\nuser = "loader"\n'
    'authenticator = "programmatic_access_token"\ntoken = "secret"\nwarehouse = "LOAD"\n'
    'load_method = { type = "internal_user_stage" }\n'
)
_UNSUNK_SUMMARY: str = (
    'MODEL (\n  description "One row per customer",\n  materialized table,\n);\n\n'
    'SELECT customer_id, 2 AS orders FROM __ref("customers")\n'
)
_SINCE_FILES: dict[str, str] = model_sink_files(
    _PROJECT.replace(
        "[targets.prod]\n",
        '[connections.local]\nkind = "duckdb"\ndatabase = "shop.duckdb"\n\n'
        '[targets.prod]\nconnection = "local"\n',
    ).replace("[targets.ci]\n", '[targets.ci]\nconnection = "local"\n')
    + _SERVING_PROD
    + _SERVING_OFF_ON_CI,
    {
        _SUMMARY_FILE: _UNSUNK_SUMMARY,
        "sql/models/customers.sql": (
            'MODEL (description "One row per customer");\n\nSELECT 1 AS customer_id\n'
        ),
        "tests/unit/test_orders_summary.sql": (
            "TEST ();\n\nWITH\n__ref__customers AS (SELECT 1 AS customer_id),\n"
            "__expected__orders_summary AS (SELECT 1 AS customer_id, 2 AS orders)\nSELECT 1\n"
        ),
        ".gitignore": "target/\n*.duckdb\n*.duckdb.wal\nlogs/\n",
    },
)


@pytest.mark.parametrize(
    "test_case",
    (
        ModelSinkCompileTestCase(
            description="a project with no sinks compiles",
            repo_files=model_sink_files(
                _PROJECT,
                {
                    _SUMMARY_FILE: 'MODEL (description "One row per customer");\n\nSELECT 1 AS customer_id\n'
                },
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="a sink every target configures or switches off compiles",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI, {_SUMMARY_FILE: _SUMMARY}
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="a sink entry without a write_strategy is refused, naming the entry",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY.replace(", write_strategy replace", "")},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "the MODEL header's sinks entry `to serving` sets no write_strategy, and SQLLoad "
                "doesn't choose one. Fix: add write_strategy replace to it"
            ),
        ),
        ModelSinkCompileTestCase(
            description="the local file switches off a sink a target doesn't configure",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD, {_SUMMARY_FILE: _SUMMARY}, local=_SERVING_OFF_ON_CI
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="a sink the local file configures delivers where the project file switches it off",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY.replace("replace))", "replace, targets (ci)))")},
                local=_SERVING_PROD.replace("prod.sinks", "ci.sinks"),
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="the local file's keys for a sink the project file switches off are checked",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY.replace("replace))", "replace, targets (ci)))")},
                local='[targets.ci.sinks.serving]\nconnection = "clickhouse_ci"\nloader_schema = "default"\n',
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "sql/models/orders_summary.sql: model orders_summary sink 'serving' on target ci "
                "(sqlbuild_local.toml): connection 'clickhouse_ci' is not defined"
            ),
        ),
        ModelSinkCompileTestCase(
            description="a sink into a DuckDB file compiles",
            repo_files=model_sink_files(
                _PROJECT
                + '\n[connections.archive]\nkind = "duckdb"\ndatabase = "archive.duckdb"\n'
                + _SERVING_PROD.replace("clickhouse_prod", "archive").replace("default", "main")
                + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="a sink into an in-memory DuckDB database names the file it needs",
            repo_files=model_sink_files(
                _PROJECT
                + '\n[connections.archive]\nkind = "duckdb"\ndatabase = ":memory:"\n'
                + _SERVING_PROD.replace("clickhouse_prod", "archive").replace("default", "main")
                + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model orders_summary sink 'serving' on target prod (sqlbuild_project.toml): "
                "[targets.prod.sinks.serving] loads into connection 'archive', an in-memory "
                "DuckDB database, so its table would vanish when the build ends: point database "
                'in [connections.archive] at a file, such as "archive.duckdb"'
            ),
        ),
        ModelSinkCompileTestCase(
            description="a sink into a MotherDuck database is refused until it is supported",
            repo_files=model_sink_files(
                _PROJECT
                + '\n[connections.archive]\nkind = "motherduck"\ndatabase = "md:archive"\n'
                + _SERVING_PROD.replace("clickhouse_prod", "archive").replace("default", "main")
                + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "[targets.prod.sinks.serving] loads into connection 'archive', but sinks into "
                "MotherDuck connections aren't supported yet"
            ),
        ),
        ModelSinkCompileTestCase(
            description="a connection problem names the file that sets connection",
            repo_files=model_sink_files(
                _PROJECT
                + _SERVING_PROD.replace("clickhouse_prod", "clickhouse_dev").replace(
                    'loader_schema = "default"\n', ""
                )
                + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
                local='[targets.prod.sinks.serving]\nloader_schema = "default"\n',
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model orders_summary sink 'serving' on target prod (sqlbuild_project.toml): "
                "connection 'clickhouse_dev' is not defined"
            ),
        ),
        ModelSinkCompileTestCase(
            description="a target that says nothing about the sink fails",
            repo_files=model_sink_files(_PROJECT + _SERVING_PROD, {_SUMMARY_FILE: _SUMMARY}),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model 'orders_summary' uses sink 'serving', which target ci doesn't configure; "
                "add [targets.ci.sinks.serving] to sqlbuild_project.toml, or set enabled = false "
                "there"
            ),
        ),
        ModelSinkCompileTestCase(
            description="a target only the local file defines must cover the sink",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
                local='[targets.mine]\nschema = "mine"\n',
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "which target mine doesn't configure; add [targets.mine.sinks.serving] to "
                "sqlbuild_local.toml"
            ),
        ),
        ModelSinkCompileTestCase(
            description="a sink narrowed to prod needs nothing on ci",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD,
                {_SUMMARY_FILE: _SUMMARY.replace("replace))", "replace, targets (prod)))")},
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="full_refresh false is SQLBuild's and SQLLoad never sees it",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY.replace("replace))", "replace, full_refresh false))")},
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="a full_refresh that is not a boolean fails",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY.replace("replace))", "replace, full_refresh 'no'))")},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model 'orders_summary': sink 'serving': full_refresh must be true or false"
            ),
        ),
        ModelSinkCompileTestCase(
            description="a write strategy SQLLoad doesn't know gets SQLLoad's message",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY.replace("replace", "upsert")},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "sql/models/orders_summary.sql: model orders_summary sink 'serving' on target prod "
                "(sqlbuild_project.toml): unknown variant `upsert`, expected one of `append`, "
                "`merge`, `delete_insert`, `replace`"
            ),
        ),
        ModelSinkCompileTestCase(
            description="a ClickHouse sink naming a database gets SQLLoad's message",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + 'database = "serving"\n' + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "[targets.prod.sinks.serving] loads into ClickHouse, which has no level above its "
                "databases: drop database and name the ClickHouse database in loader_schema"
            ),
        ),
        ModelSinkCompileTestCase(
            description="a SQLLoad problem names both files when each sets the sink's SQLLoad keys",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + 'database = "serving"\n' + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
                local='[targets.prod.sinks.serving]\nloader_schema = "default"\n',
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model orders_summary sink 'serving' on target prod (sqlbuild_project.toml and "
                "sqlbuild_local.toml): [targets.prod.sinks.serving] loads into ClickHouse"
            ),
        ),
        ModelSinkCompileTestCase(
            description="enabled true is SQLBuild's and SQLLoad never sees it",
            repo_files=model_sink_files(
                _PROJECT
                + _SERVING_PROD.replace("]\n", "]\nenabled = true\n", 1)
                + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="a table that is not text fails",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY.replace("table orders_summary", "table 2024")},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model 'orders_summary': sink 'serving': table must be a table name"
            ),
        ),
        ModelSinkCompileTestCase(
            description="an entry setting name fails before SQLLoad overwrites it, pointing to table",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY.replace("table orders_summary", "name orders_summary")},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model 'orders_summary': sink 'serving': a sinks entry can't set name; a sink "
                "delivers the model's rows, so name the table it writes with `table <table>`"
            ),
        ),
        ModelSinkCompileTestCase(
            description="a sink through a target's own connection fails",
            repo_files=model_sink_files(
                _PROJECT.replace(
                    "[targets.prod]\n",
                    '[connections.local]\nkind = "duckdb"\n\n[targets.prod]\nconnection = "local"\n',
                )
                + _SERVING_PROD.replace("clickhouse_prod", "local")
                + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "connection 'local' is one of SQLBuild's own connections (a target's, catalog's, "
                "loader's or Recall's)"
            ),
        ),
        ModelSinkCompileTestCase(
            description="a sink through an undefined connection fails",
            repo_files=model_sink_files(
                _PROJECT
                + _SERVING_PROD.replace("clickhouse_prod", "clickhouse_dev")
                + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
            ),
            expected_exit_code=1,
            expected_stderr_fragment="connection 'clickhouse_dev' is not defined",
        ),
        ModelSinkCompileTestCase(
            description="two models using the same sink are each checked",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {
                    _SUMMARY_FILE: _SUMMARY,
                    "sql/models/orders_daily.sql": _SUMMARY.replace("replace", "upsert"),
                },
            ),
            expected_exit_code=1,
            expected_stderr_fragment="model orders_daily sink 'serving' on target prod",
        ),
        ModelSinkCompileTestCase(
            description="a sink of a ClickHouse model gets SQLLoad's refusal to read it",
            repo_files=model_sink_files(
                _PROJECT.replace('adapter = "duckdb"', 'adapter = "clickhouse"')
                + _SERVING_PROD
                + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model orders_summary sink 'serving' on target prod (sqlbuild_project.toml): the "
                "model's warehouse: a clickhouse session can't be read as a source yet"
            ),
        ),
        ModelSinkCompileTestCase(
            description="two models' sinks delivering to one destination are refused",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY, "sql/models/orders_totals.sql": _SUMMARY},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model orders_totals sink 'serving' on target prod delivers to "
                "clickhouse_prod.default.orders_summary, as model orders_summary sink 'serving' "
                "(sql/models/orders_summary.sql) does, and two sinks never write one destination; "
                "give each sink its own table"
            ),
        ),
        ModelSinkCompileTestCase(
            description="two tables SQLLoad names alike, Orders and orders under snake_case, are one destination",
            repo_files=model_sink_files(
                _PROJECT + _SERVING_PROD + _SERVING_OFF_ON_CI,
                {
                    _SUMMARY_FILE: _SUMMARY.replace("table orders_summary", "table Orders"),
                    "sql/models/orders_totals.sql": _SUMMARY.replace(
                        "table orders_summary", "table orders"
                    ),
                },
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model orders_totals sink 'serving' on target prod delivers to "
                "clickhouse_prod.default.orders, as model orders_summary sink 'serving' "
                "(sql/models/orders_summary.sql) does, and two sinks never write one destination"
            ),
        ),
        ModelSinkCompileTestCase(
            description="two Snowflake sinks naming one database in different case are one destination",
            repo_files=model_sink_files(
                _PROJECT
                + _SNOWFLAKE
                + snowflake_sink("serving", "analytics", "marts")
                + snowflake_sink("mirror", "ANALYTICS", "marts")
                + _SERVING_OFF_ON_CI
                + _SERVING_OFF_ON_CI.replace("serving", "mirror"),
                {_SUMMARY_FILE: _SUMMARY_TO_SERVING_AND_MIRROR},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model orders_summary sink 'mirror' on target prod delivers to snow_prod."
            ),
        ),
        ModelSinkCompileTestCase(
            description="two Snowflake sinks naming one schema in different case are one destination",
            repo_files=model_sink_files(
                _PROJECT
                + _SNOWFLAKE
                + snowflake_sink("serving", "ANALYTICS", "marts")
                + snowflake_sink("mirror", "ANALYTICS", "MARTS")
                + _SERVING_OFF_ON_CI
                + _SERVING_OFF_ON_CI.replace("serving", "mirror"),
                {_SUMMARY_FILE: _SUMMARY_TO_SERVING_AND_MIRROR},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model orders_summary sink 'mirror' on target prod delivers to snow_prod."
            ),
        ),
        ModelSinkCompileTestCase(
            description="two Snowflake sinks of one table in different databases compile",
            repo_files=model_sink_files(
                _PROJECT
                + _SNOWFLAKE
                + snowflake_sink("serving", "ANALYTICS", "marts")
                + snowflake_sink("mirror", "ARCHIVE", "marts")
                + _SERVING_OFF_ON_CI
                + _SERVING_OFF_ON_CI.replace("serving", "mirror"),
                {_SUMMARY_FILE: _SUMMARY_TO_SERVING_AND_MIRROR},
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="two sinks of one table name in different schemas compile",
            repo_files=model_sink_files(
                _PROJECT
                + _SERVING_PROD
                + _SERVING_OFF_ON_CI
                + _SERVING_PROD.replace("serving", "mirror").replace("default", "archive")
                + _SERVING_OFF_ON_CI.replace("serving", "mirror"),
                {
                    _SUMMARY_FILE: _SUMMARY.replace(
                        "write_strategy replace)",
                        "write_strategy replace),\n"
                        "    (to mirror, table orders_summary, write_strategy replace)",
                    )
                },
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="two models' files sinks of one table name write their own default folders and compile",
            repo_files=model_sink_files(
                _PROJECT
                + '\n[connections.files]\nkind = "filesystem"\nroot = "exports"\n'
                + '\n[targets.prod.sinks.serving]\nconnection = "files"\n'
                + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY, "sql/models/orders_totals.sql": _SUMMARY},
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="one model's two sinks delivering to one destination are refused",
            repo_files=model_sink_files(
                _PROJECT
                + _SERVING_PROD
                + _SERVING_OFF_ON_CI
                + _SERVING_PROD.replace("serving", "mirror")
                + _SERVING_OFF_ON_CI.replace("serving", "mirror"),
                {
                    _SUMMARY_FILE: _SUMMARY.replace(
                        "write_strategy replace)",
                        "write_strategy replace),\n"
                        "    (to mirror, table orders_summary, write_strategy replace)",
                    )
                },
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model orders_summary sink 'mirror' on target prod delivers to "
                "clickhouse_prod.default.orders_summary, as model orders_summary sink 'serving' "
                "(sql/models/orders_summary.sql) does, and two sinks never write one destination; "
                "give each sink its own table"
            ),
        ),
        ModelSinkCompileTestCase(
            description="two DuckDB connections naming one file, written two ways, are one destination",
            repo_files=model_sink_files(
                _PROJECT
                + _TWO_DUCKDB_FILES.format(copy="./data/../archive.duckdb")
                + _SERVING_PROD.replace("clickhouse_prod", "archive").replace("default", "main")
                + _SERVING_OFF_ON_CI
                + _SERVING_PROD.replace("serving", "mirror")
                .replace("clickhouse_prod", "archive_copy")
                .replace("default", "main")
                + _SERVING_OFF_ON_CI.replace("serving", "mirror"),
                {_SUMMARY_FILE: _SUMMARY_TO_SERVING_AND_MIRROR},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model orders_summary sink 'mirror' on target prod delivers to "
                "archive.duckdb.main.orders_summary, as model orders_summary sink 'serving' "
                "(sql/models/orders_summary.sql) does, and two sinks never write one destination"
            ),
        ),
        ModelSinkCompileTestCase(
            description="a DuckDB file under ~ and the same file by its full path are one destination",
            repo_files=model_sink_files(
                _PROJECT
                + _TWO_DUCKDB_FILES.replace('"archive.duckdb"', '"~/archive.duckdb"').format(
                    copy=f"{_HOME}/archive.duckdb"
                )
                + _SERVING_PROD.replace("clickhouse_prod", "archive").replace("default", "main")
                + _SERVING_OFF_ON_CI
                + _SERVING_PROD.replace("serving", "mirror")
                .replace("clickhouse_prod", "archive_copy")
                .replace("default", "main")
                + _SERVING_OFF_ON_CI.replace("serving", "mirror"),
                {_SUMMARY_FILE: _SUMMARY_TO_SERVING_AND_MIRROR},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                f"model orders_summary sink 'mirror' on target prod delivers to "
                f"{_HOME}/archive.duckdb.main.orders_summary, as model orders_summary sink "
                "'serving' (sql/models/orders_summary.sql) does, and two sinks never write one "
                "destination"
            ),
        ),
        ModelSinkCompileTestCase(
            description="two DuckDB connections naming different files compile",
            repo_files=model_sink_files(
                _PROJECT
                + _TWO_DUCKDB_FILES.format(copy="copy.duckdb")
                + _SERVING_PROD.replace("clickhouse_prod", "archive").replace("default", "main")
                + _SERVING_OFF_ON_CI
                + _SERVING_PROD.replace("serving", "mirror")
                .replace("clickhouse_prod", "archive_copy")
                .replace("default", "main")
                + _SERVING_OFF_ON_CI.replace("serving", "mirror"),
                {_SUMMARY_FILE: _SUMMARY_TO_SERVING_AND_MIRROR},
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="a DuckDB file named like a ClickHouse connection isn't its destination",
            repo_files=model_sink_files(
                _PROJECT
                + _TWO_DUCKDB_FILES.format(copy="clickhouse_prod")
                + _SERVING_PROD.replace("default", "main")
                + _SERVING_OFF_ON_CI
                + _SERVING_PROD.replace("serving", "mirror")
                .replace("clickhouse_prod", "archive_copy")
                .replace("default", "main")
                + _SERVING_OFF_ON_CI.replace("serving", "mirror"),
                {_SUMMARY_FILE: _SUMMARY_TO_SERVING_AND_MIRROR},
            ),
            expected_exit_code=0,
            expected_stderr_fragment="",
        ),
        ModelSinkCompileTestCase(
            description="a sink in a SQLite project is refused",
            repo_files=model_sink_files(
                _PROJECT.replace('adapter = "duckdb"', 'adapter = "sqlite"')
                + _SERVING_PROD
                + _SERVING_OFF_ON_CI,
                {_SUMMARY_FILE: _SUMMARY},
            ),
            expected_exit_code=1,
            expected_stderr_fragment=(
                "model orders_summary has sinks, but SQLLoad can't read a sqlite warehouse's "
                "tables yet, so a sqlite project can't use sinks"
            ),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_model_sinks_when_compiling_then_every_delivering_target_is_checked(
    test_case: ModelSinkCompileTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="model_sinks",
        repo_files=test_case.repo_files,
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "compile"),
        project_dir=project_dir,
    )

    assert result.returncode == test_case.expected_exit_code, result.stdout + result.stderr
    assert test_case.expected_stderr_fragment in result.stderr, result.stderr


@pytest.mark.parametrize(
    "test_case",
    (
        ModelSinkSinceTestCase(
            description="adding a sink leaves the model unchanged",
            edited_model=_UNSUNK_SUMMARY.replace(
                "materialized table,\n",
                "materialized table,\n  sinks ((to serving, table orders_summary, write_strategy replace)),\n",
            ),
            expected_change_line="Changed since main: no definition changes",
        ),
        ModelSinkSinceTestCase(
            description="a materialization change still changes the model",
            edited_model=_UNSUNK_SUMMARY.replace("materialized table", "materialized view"),
            expected_change_line="Changed since main: 1 model changed",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_a_committed_model_when_adding_a_sink_then_its_tests_see_no_change(
    test_case: ModelSinkSinceTestCase,
    tmp_path: Path,
) -> None:
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="model_sinks", repo_files=_SINCE_FILES
    )
    commit_project_on_main(repository=project_dir)
    (project_dir / _SUMMARY_FILE).write_text(test_case.edited_model, encoding="utf-8")

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "test", "--run-on", "warehouse", "--since", "main", "--explain"),
        project_dir=project_dir,
    )

    assert result.returncode == 0, result.stdout + result.stderr
    assert test_case.expected_change_line in result.stdout + result.stderr, result.stdout
