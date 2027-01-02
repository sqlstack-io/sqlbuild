from __future__ import annotations

import base64
import json
import re
import shutil
import signal
import sqlite3
import subprocess
import threading
import time
from collections.abc import Callable
from contextlib import closing
from datetime import UTC, date, datetime, timedelta
from itertools import chain, product, takewhile
from pathlib import Path
from textwrap import dedent
from typing import Any, NamedTuple
from uuid import uuid4

import duckdb

from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from tests.e2e.src.sqlbuild.cli.commands.main.build._test_types import (
    DECLARED_ORDER_SOURCE_COLUMNS,
    FAN_OUT_EXPORTS,
    FAN_OUT_SLEEP_SECONDS,
    ITEM_FAN_OUT_ITEMS,
    OFFSET_CURSOR_START_LATER_EVENTS,
    SOURCE_LOAD_SLOW_SECONDS,
    BlockedAssetBuild,
    ChangedBuildStep,
    ChangedFailedBuildOutcome,
    ChangedInFlightOutcome,
    ChangedWarehouse,
    DecimalWideningE2ETestCase,
    DeferCloneBuildE2ETestCase,
    PinnedClockBuild,
    PythonFanOutBuild,
    PythonItemFanOutBuild,
    SourceLoadStartBuild,
    WarehouseRoundTripE2ETestCase,
    WatermarkEndedPeriodsTestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import (
    REPO_ROOT,
    execute_duckdb,
    prepare_inline_project,
    query_duckdb,
    repeated_key_project_files,
    row_count,
    run_sqb,
)
from tests.integration.src.sqlbuild.compiler.compiled_project.helpers import duckshop_orchestration
from tests.unit.src.sqlbuild.python_nodes.helpers import node_module_files

RAW_DATA_SCRIPT: str = "seed_raw_data.sql"
DECIMAL_WIDENING_MODEL_PATH: str = "sql/models/arrivals.sql"
DECLARED_ORDER_COLUMNS: str = (
    "ordered_at (type TIMESTAMP), order_id (type BIGINT), amount (type DECIMAL(18,3))"
)
DECLARED_ORDER_SOURCE_SQL: str = (
    "CREATE TABLE main.raw_orders AS SELECT 1::BIGINT AS order_id, 1.5::DECIMAL(18,3) AS amount, "
    "TIMESTAMP '2026-01-02 03:04:05' AS ordered_at"
)
_FINGERPRINT_TABLE_DDL: str = DuckDbAdapter().render_create_fingerprint_table_sql(
    database=None, schema="main"
)
_REPEATED_KEYS_TOML: str = (
    'name = "repeated_keys"\nadapter = "duckdb"\n\n'
    '[connection]\ndatabase = "repeated_keys.duckdb"\n'
)


def decimal_widening_model(
    test_case: DecimalWideningE2ETestCase, *, value: str, columns_config: str
) -> str:
    """The DuckShop fixture model with the case's policy, declared columns and value."""

    model: str = (
        REPO_ROOT / "benchmarks/duckshop/edge_cases/decimal_widening" / DECIMAL_WIDENING_MODEL_PATH
    ).read_text(encoding="utf-8")
    for fixture_text in ("  on_schema_change append_new_columns,\n", "SELECT 1.5 AS amount"):
        assert fixture_text in model, (
            f"the decimal widening fixture no longer holds {fixture_text!r}"
        )
    return model.replace(
        "  on_schema_change append_new_columns,\n",
        f"  on_schema_change {test_case.on_schema_change},\n{columns_config}",
    ).replace("SELECT 1.5 AS amount", f"SELECT {value} AS amount")


def take_raw_data_sql(project_dir: Path) -> str:
    """Remove the fixture's raw data script from the project and return its SQL.

    The script loads source rows before the first build; it is not part of the project, so it
    leaves the project before SQLBuild reads it.
    """

    script: Path = project_dir / RAW_DATA_SCRIPT
    sql: str = script.read_text(encoding="utf-8")
    script.unlink()
    return sql


def run_replay_command(
    *, command: tuple[str, ...], project_dir: Path
) -> subprocess.CompletedProcess[str]:
    """Run a successful replay lifecycle command and retain its output."""
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", *command), project_dir=project_dir
    )
    assert result.returncode == 0, result.stdout + result.stderr
    return result


def replay_order_rows(*, db_path: Path, table: str) -> list[tuple[object, ...]]:
    """Read complete replay results in deterministic order."""
    return query_duckdb(
        db_path=db_path, sql=f"SELECT order_date, amount_cents FROM main.{table} ORDER BY 1"
    )


def capped_microbatch_project_files(
    *, limit_action: str, project_limit: str = ""
) -> dict[str, str]:
    """Build a direct DuckDB project with one capped producer and plain consumer."""

    return {
        "sqlbuild_project.toml": dedent(
            f"""
            name = "capped_microbatch"
            adapter = "duckdb"

            [connection]
            database = "regression.duckdb"
            {project_limit}
            """
        ).strip()
        + "\n",
        "sql/sources/raw.yml": dedent(
            """
            sources:
              - name: raw_events
                description: Test source raw_events.
                schema: main
                table: raw_events
            """
        ).strip()
        + "\n",
        "sql/models/capped_events.sql": dedent(
            f"""
            MODEL (description "Test model capped_events.",
              materialized incremental,
              incremental_strategy delete_insert,
              incremental_mode microbatch,
              microbatch_strategy watermark,
              cursor event_time,
              cursor_type timestamp,
              cursor_grain day,
              cursor_start '2026-01-01',
              cursor_end '2026-01-06',
              cursor_watermark_mode all,
              cursor_inputs (
                raw_events (column event_time, roles [filter, watermark]),
              ),
              batch_size 1d,
              lookback 1d,
              microbatch_limit (
                max_batches 3,
                action {limit_action},
              ),
            );
            SELECT id, event_time
            FROM __source("raw_events")
            """
        ).strip()
        + "\n",
        "sql/models/downstream_events.sql": dedent(
            """
            MODEL (description "Test model downstream_events.", materialized view);
            SELECT id, event_time
            FROM __ref("capped_events")
            """
        ).strip()
        + "\n",
    }


def capped_watermark_consumer_project_files(*, limit_action: str) -> dict[str, str]:
    """Build an invalid project whose watermark consumer reads a capped producer."""

    repo_files: dict[str, str] = capped_microbatch_project_files(limit_action=limit_action)
    repo_files["sql/models/downstream_events.sql"] = (
        dedent(
            """
            MODEL (description "Test model downstream_events.",
              materialized incremental,
              incremental_strategy delete_insert,
              incremental_mode microbatch,
              microbatch_strategy watermark,
              cursor event_time,
              cursor_type timestamp,
              cursor_grain day,
              cursor_start '2026-01-01',
              cursor_watermark_mode all,
              cursor_inputs (
                capped_events (column event_time, roles [filter, watermark]),
              ),
              batch_size 1d,
              lookback 1d,
            );
            SELECT id, event_time
            FROM __ref("capped_events")
            """
        ).strip()
        + "\n"
    )
    return repo_files


def capped_filter_join_consumer_project_files(*, limit_action: str) -> dict[str, str]:
    """Build a project whose microbatch consumer filters a capped producer and joins its source."""

    repo_files: dict[str, str] = capped_microbatch_project_files(limit_action=limit_action)
    repo_files["sql/models/downstream_events.sql"] = (
        dedent(
            """
            MODEL (description "Test model downstream_events.",
              materialized incremental,
              incremental_strategy delete_insert,
              incremental_mode microbatch,
              microbatch_strategy watermark,
              cursor event_time,
              cursor_type timestamp,
              cursor_grain day,
              cursor_start '2026-01-01',
              cursor_watermark_mode all,
              cursor_inputs (
                capped_events (column event_time, roles [filter]),
                raw_events (column event_time, roles [watermark]),
              ),
              batch_size 1d,
            );
            SELECT capped.id, capped.event_time
            FROM __ref("capped_events") AS capped
            JOIN __source("raw_events") AS raw_events USING (id)
            """
        ).strip()
        + "\n"
    )
    return repo_files


def prepare_defer_clone_project(
    *,
    tmp_path: Path,
    project_name: str,
    upstream_sql: str,
    downstream_sql: str,
) -> Path:
    """Write a direct-mode project with clone policies for defer-clone E2Es."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name=project_name,
        repo_files={
            "sqlbuild_project.toml": dedent(
                f"""
                name = "{project_name}"
                adapter = "duckdb"
                default_target = "dev"

                [connection]
                database = "warehouse.duckdb"

                [targets.prod]
                schema = "prod"

                [targets.prod.clone]
                allow_as_clone_origin = true

                [targets.dev]
                schema = "dev"

                [targets.dev.clone]
                allow_as_clone_destination = true
                """
            ).strip()
            + "\n",
            "sql/models/upstream.sql": upstream_sql,
            "sql/models/downstream.sql": downstream_sql,
        },
    )


def assert_defer_clone_build_case(*, tmp_path: Path, test_case: DeferCloneBuildE2ETestCase) -> None:
    """Run and assert one direct-mode defer-clone E2E case."""

    project_dir: Path = prepare_defer_clone_project(
        tmp_path=tmp_path,
        project_name=test_case.project_name,
        upstream_sql=test_case.initial_upstream_sql,
        downstream_sql=test_case.downstream_sql,
    )
    prod_result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.prod_build_command,
        project_dir=project_dir,
    )
    assert prod_result.returncode == 0, prod_result.stderr or prod_result.stdout
    project_config_path: Path = project_dir / "sqlbuild_project.toml"
    project_config_path.write_text(
        project_config_path.read_text(encoding="utf-8").replace(
            '[targets.prod]\nschema = "prod"',
            '[targets.prod]\nschema = "prod"\n\n[targets.prod.connection]\n'
            'database = "${ENV:SQLBUILD_TEST_UNUSED_DEFER_ORIGIN_DATABASE}"',
        ),
        encoding="utf-8",
    )
    (project_dir / "sql" / "models" / "upstream.sql").write_text(
        test_case.changed_upstream_sql,
        encoding="utf-8",
    )

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=test_case.dev_build_command,
        project_dir=project_dir,
    )

    assert result.returncode == 0, result.stderr or result.stdout
    expected_fragment: str
    for expected_fragment in test_case.expected_stdout_fragments:
        assert expected_fragment in result.stdout
    unexpected_fragment: str
    for unexpected_fragment in test_case.unexpected_stdout_fragments:
        assert unexpected_fragment not in result.stdout
    db_path: Path = project_dir / "warehouse.duckdb"
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT id, label FROM prod.upstream ORDER BY id",
    ) == list(test_case.expected_prod_upstream_rows)
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT id, label FROM dev.upstream ORDER BY id",
    ) == list(test_case.expected_dev_upstream_rows)
    assert query_duckdb(
        db_path=db_path,
        sql="SELECT id, label FROM dev.downstream ORDER BY id",
    ) == list(test_case.expected_dev_downstream_rows)
    assert query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT node_type, node_name FROM dev._sqlbuild_fingerprints "
            "WHERE node_type = 'model' ORDER BY node_name"
        ),
    ) == list(test_case.expected_fingerprint_rows)


def prepare_build_test_audit_flag_project(*, tmp_path: Path, project_name: str) -> Path:
    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name=project_name,
        repo_files={
            "sqlbuild_project.toml": dedent(
                f"""
                name = "{project_name}"
                adapter = "duckdb"

                [connection]
                database = "warehouse.duckdb"
                """
            ).strip()
            + "\n",
            "sql/models/orders.sql": dedent(
                """
                MODEL (description "Test model orders.",
                  materialized table,
                  columns (order_id (audits [not_null])),
                );

                SELECT 1 AS order_id
                """
            ).strip()
            + "\n",
            "tests/unit/test_orders.sql": dedent(
                """
                TEST();

                WITH
                __ref__orders AS (SELECT 1 AS order_id),
                __expected__orders AS (SELECT 1 AS order_id)
                SELECT 1
                """
            ).strip()
            + "\n",
            **node_module_files(
                "python/nodes/checks/orders.py",
                dedent(
                    """
                from sqlbuild.checks import check
                from sqlbuild.refs import model


                @check(depends_on=model("orders"))
                def check_orders_exist(ctx):
                    '''Test check check_orders_exist.'''
                    return ctx.pass_()
                """
                ).lstrip(),
            ),
        },
    )


def build_freshness_error_branch_source_yml(
    *,
    order_id: int,
    customer_id: int,
    order_freshness_query: str,
    customer_freshness_query: str,
) -> str:
    return (
        dedent(
            f"""
        sources:
          - name: raw_orders
            description: Test source raw_orders.
            expression: SELECT {order_id} AS order_id
            freshness:
              strategy: sql
              type: timestamp
              query: {order_freshness_query}
              age_policy:
                error_after: 1h
          - name: raw_customers
            description: Test source raw_customers.
            expression: SELECT {customer_id} AS customer_id
            freshness:
              strategy: sql
              type: timestamp
              query: {customer_freshness_query}
              age_policy:
                error_after: 1h
        """
        ).strip()
        + "\n"
    )


def replay_microbatch_model_sql(*, value_expression: str, replay_policy: str = "bounded-2h") -> str:
    """Build a replay-on-change microbatch model used by lifecycle E2E tests."""

    return (
        dedent(
            f"""
            MODEL (description "Test model.",
              materialized incremental,
              incremental_strategy delete_insert,
              incremental_mode microbatch,
              microbatch_strategy watermark,
              cursor_watermark_mode all,
              cursor event_time,
              cursor_type timestamp,
              cursor_grain hour,
              cursor_inputs (
                raw_events (column event_time, roles [filter, watermark]),
              ),
              batch_size 1h,
              batch_concurrency 2,
              replay_on_change {replay_policy},
            );

            SELECT id, event_time, {value_expression} AS value
            FROM __source("raw_events")
            WHERE event_time >= __cursor_start()
              AND event_time < __cursor_end()
            """
        ).strip()
        + "\n"
    )


def direct_microbatch_project_toml(
    *, project_name: str, database_name: str, settings_toml: str
) -> str:
    """Build a direct DuckDB project config for microbatch lifecycle E2Es."""

    return (
        f'name = "{project_name}"\n'
        'adapter = "duckdb"\n\n'
        "[connection]\n"
        f'database = "{database_name}"\n'
        f"{settings_toml}"
    )


def raw_events_source_yml() -> str:
    """Return the canonical raw-events source declaration."""

    return (
        "sources:\n  - name: raw_events\n    description: Test source raw_events.\n"
        "    schema: main\n    table: raw_events\n"
    )


def timestamp_microbatch_model_sql(
    *,
    value_expression: str,
    batch_concurrency: int,
    replay_policy: str,
    extra_config: str = "",
) -> str:
    """Build a timestamp delete/insert microbatch model for lifecycle E2Es."""

    return (
        dedent(
            f"""
            MODEL (description "Test model.",
              materialized incremental,
              incremental_strategy delete_insert,
              incremental_mode microbatch,
              microbatch_strategy watermark,
              cursor_watermark_mode all,
              cursor event_time,
              cursor_type timestamp,
              cursor_grain hour,
              cursor_inputs (
                raw_events (column event_time, roles [filter, watermark]),
              ),
              batch_size 1h,
              batch_concurrency {batch_concurrency},
              replay_on_change {replay_policy},
              {extra_config}
            );

            SELECT id, event_time, {value_expression} AS value
            FROM __source("raw_events")
            WHERE event_time >= __cursor_start()
              AND event_time < __cursor_end()
            """
        ).strip()
        + "\n"
    )


def rebuild_generation_model_sql(*, value_expression: str) -> str:
    """A fully replayed timestamp microbatch model whose `id` audit fails on a NULL id."""

    return timestamp_microbatch_model_sql(
        value_expression=value_expression,
        batch_concurrency=2,
        replay_policy="full",
        extra_config=(
            "columns (id (type INTEGER, audits [not_null]), "
            "event_time (type TIMESTAMP), value (type VARCHAR)),"
        ),
    )


def prepare_replay_microbatch_project(
    *, tmp_path: Path, project_name: str, database_name: str, replay_policy: str
) -> tuple[Path, Path]:
    """Prepare a direct concurrent replay lifecycle project."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name=project_name,
        repo_files={
            "sqlbuild_project.toml": direct_microbatch_project_toml(
                project_name=project_name,
                database_name=database_name,
                settings_toml=("\n[settings]\nconcurrency = 3\nmicrobatch_concurrency = true\n"),
            ),
            "sql/sources/raw.yml": raw_events_source_yml(),
            "sql/models/orders.sql": timestamp_microbatch_model_sql(
                value_expression="CAST(payload AS INTEGER)",
                batch_concurrency=3,
                replay_policy=replay_policy,
            ),
        },
    )
    return project_dir, project_dir / database_name


def dropped_incremental_project_files(*, incremental_strategy: str) -> dict[str, str]:
    """Return a DuckDB project with one timestamp-cursor incremental order model."""

    return {
        "sqlbuild_project.toml": (
            'name = "dropped_orders"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "dropped_orders.duckdb"\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
            "    schema: main\n    table: raw_orders\n"
        ),
        "sql/models/orders.sql": (
            "MODEL (description 'Test model orders.',\n"
            "  materialized incremental,\n"
            f"  incremental_strategy {incremental_strategy},\n"
            "  unique_key id,\n"
            "  cursor ordered_at,\n"
            "  cursor_type timestamp,\n"
            "  cursor_grain day,\n"
            "  cursor_start '2026-01-02',\n"
            ");\n\n"
            'SELECT id, ordered_at FROM __source("raw_orders")\n'
        ),
    }


class FingerprintFailureBuilds(NamedTuple):
    """A refused-fingerprint build, its leftover deltas, then a `--changed` build, with plans."""

    failed_build: subprocess.CompletedProcess[str]
    leftover_deltas: list[tuple[Any, ...]]
    failed_plan: dict[str, bool]
    recovery_build: subprocess.CompletedProcess[str]
    recovered_plan: dict[str, bool]


def fingerprint_failure_project_files(*, version: int) -> dict[str, str]:
    """Return a DuckDB project with two table models, an incremental and a seed."""

    return {
        "sqlbuild_project.toml": (
            'name = "fingerprint_orders"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "fingerprint_orders.duckdb"\n'
        ),
        "sql/models/orders.sql": (
            "MODEL (description 'Test model orders.', materialized table);\n\n"
            f"SELECT {version} AS order_id\n"
        ),
        "sql/models/order_ids.sql": (
            "MODEL (description 'Test model order_ids.', materialized table);\n\n"
            'SELECT order_id FROM __ref("orders")\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
            "    schema: main\n    table: raw_orders\n"
        ),
        "sql/models/order_events.sql": (
            "MODEL (description 'Test model order_events.',\n"
            "  materialized incremental,\n"
            "  incremental_strategy append,\n"
            "  cursor ordered_at,\n"
            "  cursor_type timestamp,\n"
            "  cursor_grain day,\n"
            "  cursor_start '2026-01-01',\n"
            ");\n\n"
            f'SELECT id + {version} AS event_id, ordered_at FROM __source("raw_orders")\n'
        ),
        "sql/seeds/regions.csv": f"region_id\n{version}\n",
        "sql/seeds/schema.yml": (
            "seeds:\n  - name: regions\n    description: Test seed regions.\n"
            "    columns:\n      - name: region_id\n        type: INTEGER\n"
        ),
    }


def reject_new_fingerprint_rows(*, db_path: Path, node_names: tuple[str, ...]) -> None:
    """Make the fingerprint table refuse new rows for the named nodes, keeping existing rows."""

    with closing(duckdb.connect(str(db_path))) as connection:
        connection.execute(_FINGERPRINT_TABLE_DDL)
        cutoff: object = connection.execute(
            "SELECT coalesce(max(ts), TIMESTAMP '1970-01-01') FROM main._sqlbuild_fingerprints"
        ).fetchall()[0][0]
    names: str = ", ".join(f"'{name}'" for name in node_names)
    _recreate_fingerprint_table(
        db_path=db_path,
        constraint=f", CHECK (node_name NOT IN ({names}) OR ts <= TIMESTAMP '{cutoff}')",
    )


def accept_fingerprint_rows(*, db_path: Path) -> None:
    """Recreate the fingerprint table without constraints, keeping its rows."""

    _recreate_fingerprint_table(db_path=db_path, constraint="")


def recorded_current_nodes(*, project_dir: Path) -> dict[str, bool]:
    """Whether each model's and seed's latest fingerprint records its current definition."""

    planned: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "plan", "--json"), project_dir=project_dir
    )
    plan: dict[str, Any] = json.loads(planned.stdout)
    return {
        **{
            model["name"]: model["built_version_hash"] == model["expected_version_hash"]
            for model in plan["models"]
        },
        **{seed["name"]: seed["reason"] == "no_change" for seed in plan["seeds"]},
    }


def run_rejected_fingerprint_builds(*, project_dir: Path) -> FingerprintFailureBuilds:
    """Build with three nodes' fingerprints refused, then build `--changed`, planning after each."""

    db_path: Path = project_dir / "fingerprint_orders.duckdb"
    reject_new_fingerprint_rows(db_path=db_path, node_names=("orders", "order_events", "regions"))
    failed_build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    leftover_deltas: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT table_name FROM information_schema.tables "
            "WHERE table_name LIKE '%\\_\\_delta' ESCAPE '\\'"
        ),
    )
    accept_fingerprint_rows(db_path=db_path)
    failed_plan: dict[str, bool] = recorded_current_nodes(project_dir=project_dir)
    recovery_build: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--changed"), project_dir=project_dir
    )
    return FingerprintFailureBuilds(
        failed_build=failed_build,
        leftover_deltas=leftover_deltas,
        failed_plan=failed_plan,
        recovery_build=recovery_build,
        recovered_plan=recorded_current_nodes(project_dir=project_dir),
    )


def assert_fingerprint_failure_then_rerun(
    *, project_dir: Path, builds: FingerprintFailureBuilds, expected_order_ids: list[tuple[int]]
) -> None:
    """Assert R010 failures leave stale fingerprints, then a full rerun records them all."""

    failed_output: str = builds.failed_build.stdout + builds.failed_build.stderr
    recovery: subprocess.CompletedProcess[str] = builds.recovery_build
    assert builds.failed_build.returncode == 1, failed_output
    assert "[R010] fingerprint write failed for model 'orders'" in failed_output
    assert "[R010] fingerprint write failed for model 'order_events'" in failed_output
    assert "[R010] fingerprint write failed for seed 'regions'" in failed_output
    assert "SKIP     upstream orders failed" in failed_output
    assert builds.leftover_deltas == []
    assert {name: builds.failed_plan[name] for name in ("orders", "order_events", "regions")} == {
        "orders": False,
        "order_events": False,
        "regions": False,
    }
    assert recovery.returncode == 0, recovery.stdout + recovery.stderr
    assert "4 of 4 selected models and seeds run; 0 unchanged are skipped" in recovery.stdout
    assert (
        query_duckdb(
            db_path=project_dir / "fingerprint_orders.duckdb",
            sql="SELECT order_id FROM main.order_ids",
        )
        == expected_order_ids
    )
    assert builds.recovered_plan == {
        "orders": True,
        "order_ids": True,
        "order_events": True,
        "regions": True,
    }


def _recreate_fingerprint_table(*, db_path: Path, constraint: str) -> None:
    with closing(duckdb.connect(str(db_path))) as connection:
        connection.execute(_FINGERPRINT_TABLE_DDL)
        connection.execute("ALTER TABLE main._sqlbuild_fingerprints RENAME TO _fingerprints_old")
        connection.execute(_FINGERPRINT_TABLE_DDL[:-1] + constraint + ")")
        connection.execute(
            "INSERT INTO main._sqlbuild_fingerprints SELECT * FROM main._fingerprints_old"
        )
        connection.execute("DROP TABLE main._fingerprints_old")


ATTACHED_AUDIT_GATE_DATABASE: str = "gate_shop.duckdb"
_GATE_AUDIT_TEMPLATE: str = (
    "AUDIT ();\n\n"
    "SELECT s.code FROM @relation s\n"
    "LEFT JOIN {read} a USING (code)\n"
    "WHERE a.code IS NULL\n"
)
_GATE_TARGET_FILES: dict[str, dict[str, str]] = {
    "model": {
        "sql/models/orders.sql": (
            "MODEL (description 'Test model orders.', "
            "materialized table, audits [code_check (severity error)]);\n\n"
            "SELECT '{code}' AS code\n"
        ),
        "sql/models/order_summary.sql": (
            'MODEL (description "Test model order_summary.", '
            'materialized table);\n\nSELECT code FROM __ref("orders")\n'
        ),
    },
    "source": {
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
            "    schema: main\n    table: raw_orders\n"
            "    audits:\n      - code_check:\n          severity: error\n"
        ),
        "sql/models/staged_orders.sql": (
            'MODEL (description "Test model staged_orders.", '
            'materialized table);\n\nSELECT code FROM __source("raw_orders")\n'
        ),
    },
    "seed": {
        "sql/seeds/order_codes.yml": (
            "seeds:\n  - name: order_codes\n    description: Test seed order_codes.\n"
            "    columns:\n      - name: code\n"
            "        type: VARCHAR\n    audits:\n      - code_check:\n          severity: error\n"
        ),
        "sql/seeds/order_codes.csv": "code\n{code}\n",
        "sql/models/coded_orders.sql": (
            'MODEL (description "Test model coded_orders.", '
            'materialized table);\n\nSELECT code FROM __seed("order_codes")\n'
        ),
    },
}
_GATE_PRE_EXISTING_TABLES: dict[str, tuple[str, ...]] = {
    "model": ("CREATE TABLE main.orders AS SELECT 'previous' AS code",),
    "source": ("CREATE TABLE main.raw_orders AS SELECT '{code}' AS code",),
    "seed": ("CREATE TABLE main.order_codes AS SELECT 'previous' AS code",),
}


def prepare_attached_audit_gate_project(
    *, tmp_path: Path, target_kind: str, order_code: str, read: str = '__ref("valid_codes")'
) -> Path:
    """Write a project whose code_check audit on one target reads the valid_codes model."""

    files: dict[str, str] = {
        "sqlbuild_project.toml": (
            'name = "gate_shop"\nadapter = "duckdb"\n\n'
            f'[connection]\ndatabase = "{ATTACHED_AUDIT_GATE_DATABASE}"\n'
        ),
        "sql/audits/generic/code_check.sql": _GATE_AUDIT_TEMPLATE.format(read=read),
        "sql/models/valid_codes.sql": (
            "MODEL (description 'Test model valid_codes.', "
            "materialized table);\n\n"
            "WITH valid(code) AS (VALUES ('A'), ('B'))\nSELECT code FROM valid\n"
        ),
    }
    files.update(
        {
            path: contents.replace("{code}", order_code)
            for path, contents in _GATE_TARGET_FILES[target_kind].items()
        }
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="gate_shop", repo_files=files
    )
    statement: str
    for statement in _GATE_PRE_EXISTING_TABLES[target_kind]:
        execute_duckdb(
            db_path=project_dir / ATTACHED_AUDIT_GATE_DATABASE,
            sql=statement.replace("{code}", order_code),
        )
    return project_dir


def prepare_nested_source_gate_project(*, tmp_path: Path, raw_code: str) -> Path:
    """Write a project whose model audit reads a source that has an audit reading a model."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="gate_shop",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "gate_shop"\nadapter = "duckdb"\n\n'
                f'[connection]\ndatabase = "{ATTACHED_AUDIT_GATE_DATABASE}"\n'
            ),
            "sql/sources/raw.yml": (
                "sources:\n  - name: raw_codes\n    description: Test source raw_codes.\n"
                "    schema: main\n    table: raw_codes\n"
                "    audits:\n      - source_check:\n          severity: error\n"
            ),
            "sql/audits/generic/source_check.sql": _GATE_AUDIT_TEMPLATE.format(
                read='__ref("valid_codes")'
            ),
            "sql/audits/generic/order_check.sql": _GATE_AUDIT_TEMPLATE.format(
                read='__source("raw_codes")'
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Test model orders.', "
                "materialized table, audits [order_check (severity error)]);\n\n"
                "SELECT 'A' AS code\n"
            ),
            "sql/models/valid_codes.sql": (
                "MODEL (description 'Test model valid_codes.', materialized table);\n\n"
                "WITH valid(code) AS (VALUES ('A'), ('B'))\nSELECT code FROM valid\n"
            ),
        },
    )
    execute_duckdb(
        db_path=project_dir / ATTACHED_AUDIT_GATE_DATABASE,
        sql=f"CREATE TABLE main.raw_codes AS SELECT * FROM (VALUES ('A'), ('{raw_code}')) t(code)",
    )
    return project_dir


def build_check_outcomes(stdout: str) -> dict[tuple[object, object], tuple[object, object]]:
    """Map (check name, asset) to (attachment kind, status) from build JSON output."""

    return {
        (check["name"], check.get("asset_name")): (check["attachment_kind"], check["status"])
        for check in json.loads(stdout)["checks"]
    }


def integration_attempt_outcomes(records_path: Path) -> dict[object, tuple[object, object]]:
    """Map each resource ID to its attempt's event type and error code from integration records."""

    return {
        record["resource_id"]: (record["event_type"], record.get("error_code"))
        for record in map(json.loads, records_path.read_text(encoding="utf-8").splitlines())
    }


def build_asset_names(stdout: str) -> tuple[str, ...]:
    """Return the asset names reported by build JSON output."""

    return tuple(asset["name"] for asset in json.loads(stdout)["assets"])


AUDIT_ERROR_DATABASE: str = "error_shop.duckdb"
_BROKEN_AUDIT: str = (
    "AUDIT ();\n\nSELECT r.* FROM @relation r JOIN main.missing_lookup m ON r.code = m.code\n"
)
_AUDIT_ERROR_TARGET_FILES: dict[str, dict[str, str]] = {
    "source": {
        "sql/sources/raw.yml": (
            "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
            "    schema: main\n    table: raw_orders\n"
            "    audits:\n      - broken_check:\n          severity: {severity}\n"
        ),
        "sql/audits/generic/broken_check.sql": _BROKEN_AUDIT,
        "sql/models/staged_orders.sql": (
            'MODEL (description "Test model staged_orders.", '
            'materialized table);\n\nSELECT code FROM __source("raw_orders")\n'
        ),
    },
    "seed": {
        "sql/seeds/order_codes.yml": (
            "seeds:\n  - name: order_codes\n    description: Test seed order_codes.\n"
            "    columns:\n      - name: code\n"
            "        type: VARCHAR\n    audits:\n      - broken_check:\n"
            "          severity: {severity}\n"
        ),
        "sql/seeds/order_codes.csv": "code\nA\n",
        "sql/audits/generic/broken_check.sql": _BROKEN_AUDIT,
        "sql/models/coded_orders.sql": (
            'MODEL (description "Test model coded_orders.", '
            'materialized table);\n\nSELECT code FROM __seed("order_codes")\n'
        ),
    },
    "end": {
        "sql/models/orders.sql": "MODEL (description 'Test model orders.', "
        "materialized table);\n\nSELECT 'A' AS code\n",
        "sql/models/customers.sql": "MODEL (description 'Test model customers.', "
        "materialized table);\n\nSELECT 'A' AS code\n",
        "sql/audits/singular/broken_check.sql": (
            "AUDIT (severity {severity});\n\n"
            'SELECT o.code FROM __ref("orders") o JOIN __ref("customers") c USING (code)\n'
            "JOIN main.missing_lookup m USING (code)\n"
        ),
    },
}


def prepare_audit_error_project(*, tmp_path: Path, audit_kind: str, severity: str) -> Path:
    """Write a project whose broken_check audit reads a relation that does not exist."""

    files: dict[str, str] = {
        "sqlbuild_project.toml": (
            'name = "error_shop"\nadapter = "duckdb"\n\n'
            f'[connection]\ndatabase = "{AUDIT_ERROR_DATABASE}"\n'
        ),
    }
    files.update(
        {
            path: contents.replace("{severity}", severity)
            for path, contents in _AUDIT_ERROR_TARGET_FILES[audit_kind].items()
        }
    )
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="error_shop", repo_files=files
    )
    execute_duckdb(
        db_path=project_dir / AUDIT_ERROR_DATABASE,
        sql="CREATE TABLE main.raw_orders AS SELECT 'A' AS code",
    )
    return project_dir


def audit_check_by_name(*, stdout: str, name: str) -> dict[str, object]:
    """Return the build JSON check with the given name."""

    return {check["name"]: check for check in json.loads(stdout)["checks"]}[name]


def build_asset_statuses(stdout: str) -> dict[str, str]:
    """Map asset names to their status in build JSON output."""

    return {asset["name"]: asset["status"] for asset in json.loads(stdout)["assets"]}


def prepare_audit_read_plan_project(*, tmp_path: Path) -> Path:
    """Write a project whose stg_orders column audit reads a seed its SQL does not read."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="plan_shop",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "plan_shop"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "plan_shop.duckdb"\n'
            ),
            "sql/seeds/waffle_types.yml": (
                "seeds:\n  - name: waffle_types\n    description: Test seed waffle_types.\n"
                "    columns:\n"
                "      - name: waffle_type_id\n        type: BIGINT\n"
            ),
            "sql/seeds/waffle_types.csv": "waffle_type_id\n1\n",
            "sql/models/stg_orders.sql": (
                "MODEL (description 'Test model stg_orders.',"
                "\n  materialized table,\n  columns (\n    waffle_type_id (\n"
                '      audits [relationships (to __seed("waffle_types"), field waffle_type_id)],\n'
                "    ),\n  ),\n);\n\nSELECT 1 AS waffle_type_id\n"
            ),
        },
    )


EXPLICIT_REFERENCE_MODELS: str = "sql/models/sales"
EXPLICIT_REFERENCE_MACRO_PATH: str = "sql/models/sales/_sqlbuild/_macros/python/unions.py"
EXPLICIT_REFERENCE_HOOK_PATH: str = "sql/models/sales/_sqlbuild/_hooks/python/lookups.py"
EXPLICIT_REFERENCE_MACROS: str = (
    "def union_all(relations):\n"
    "    return ' UNION ALL '.join(\n"
    "        f'SELECT order_id, amount FROM {relation}' for relation in relations\n"
    "    )\n"
)
EXPLICIT_REFERENCE_HOOKS: str = (
    "from sqlbuild.hooks import hook\n"
    "from sqlbuild.refs import model\n\n\n"
    '@hook(reads=model("stg_customers"))\n'
    "def record_customers(ctx):\n"
    '    """Test hook record_customers."""\n    customers = ctx.relation(model("stg_customers"))\n'
    "    ctx.execute_sql(\n"
    '        f"CREATE OR REPLACE TABLE customer_counts AS SELECT count(*) AS n FROM {customers}"\n'
    "    )\n"
)


def explicit_reference_project_files(
    *, overrides: dict[str, str], enforce_explicit: bool = True
) -> dict[str, str]:
    """Return a DuckDB project using typed macro references and a hook with declared reads."""

    references: str = f"\n[references]\nenforce_explicit = {str(enforce_explicit).lower()}\n"
    return {
        "sqlbuild_project.toml": (
            'name = "explicit_refs"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "warehouse.duckdb"\n' + references
        ),
        f"{EXPLICIT_REFERENCE_MODELS}/stg_orders_eu.sql": (
            "MODEL (description 'Test model stg_orders_eu.', "
            "materialized table);\nSELECT 1 AS order_id, 10 AS amount\n"
        ),
        f"{EXPLICIT_REFERENCE_MODELS}/stg_orders_us.sql": (
            "MODEL (description 'Test model stg_orders_us.', "
            "materialized table);\nSELECT 2 AS order_id, 20 AS amount\n"
        ),
        f"{EXPLICIT_REFERENCE_MODELS}/stg_customers.sql": (
            "MODEL (description 'Test model stg_customers.', "
            "materialized table);\nSELECT 1 AS customer_id\n"
        ),
        f"{EXPLICIT_REFERENCE_MODELS}/all_orders.sql": (
            "MODEL (description 'Test model all_orders.', materialized table);\n"
            '@py.union_all([__ref("stg_orders_eu"), __ref("stg_orders_us")])\n'
        ),
        f"{EXPLICIT_REFERENCE_MODELS}/orders_summary.sql": (
            'MODEL (description "Test model orders_summary.", '
            'materialized table, post_hooks [python("record_customers")]);\n'
            'SELECT count(*) AS order_count FROM __ref("all_orders")\n'
        ),
        EXPLICIT_REFERENCE_MACRO_PATH: EXPLICIT_REFERENCE_MACROS,
        EXPLICIT_REFERENCE_HOOK_PATH: EXPLICIT_REFERENCE_HOOKS,
    } | overrides


def explicit_reference_literal_loader(*, table: str) -> str:
    """Return loaders ``raw_regions`` and ``raw_customers``; the latter queries ``table``."""

    return (
        "from sqlbuild.loaders import loader\n\n\n"
        "@loader(write_strategy='replace')\n"
        "def raw_regions(ctx):\n"
        "    '''Test loader raw_regions.'''\n    return [{'id': 1}]\n\n\n"
        "@loader(write_strategy='replace')\n"
        "def raw_customers(ctx):\n"
        f'    """Test loader raw_customers."""\n    ctx.query("SELECT count(*) FROM {table}")\n'
        "    return [{'id': 1}]\n"
    )


PYTHON_NODE_SELECTION_DATABASE: str = "warehouse.duckdb"


def _counting_python_node(*, decorator: str, name: str, ref: str, returned: str) -> str:
    return (
        f"@{decorator}(depends_on={ref})\n"
        f"def {name}(ctx):\n"
        f'    """Test {decorator} {name}."""\n'
        f"    relation = ctx.relation({ref})\n"
        f'    ctx.execute_sql(f"CREATE OR REPLACE TABLE main.{name}_result AS '
        f'SELECT count(*) AS n FROM {{relation}}")\n'
        f"    return {returned}\n\n\n"
    )


def python_node_selection_project_files(*, orders_sql: str) -> dict[str, str]:
    """Return a DuckDB project whose assets count managed, unmanaged, and model rows."""

    task_nodes: str = "".join(
        _counting_python_node(decorator="asset", name=name, ref=ref, returned="None")
        for name, ref in (
            ("count_customers", 'source("raw_customers")'),
            ("count_raw_orders", 'source("raw_orders")'),
            ("count_orders", 'model("orders")'),
            ("count_order_summary", 'model("order_summary")'),
        )
    )
    asset_nodes: str = "".join(
        _counting_python_node(
            decorator="asset", name=name, ref=ref, returned="ctx.result(materialized=True)"
        )
        for name, ref in (
            ("customers_extract", 'source("raw_customers")'),
            ("orders_extract", 'model("orders")'),
        )
    )
    return {
        "sqlbuild_project.toml": (
            'name = "order_nodes"\nadapter = "duckdb"\n\n'
            f'[connection]\ndatabase = "{PYTHON_NODE_SELECTION_DATABASE}"\n'
        ),
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_orders\n    description: Test source raw_orders.\n"
            "    schema: main\n    table: raw_orders\n"
            "  - name: raw_customers\n    description: Test source raw_customers.\n"
            "    managed: true\n"
            "    columns:\n      - name: customer_id\n        type: BIGINT\n"
        ),
        "python/nodes/loaders/customers/loader.py": (
            "from sqlbuild.loaders import loader\n\n\n"
            "@loader(write_strategy='replace')\ndef raw_customers(ctx):\n"
            "    '''Test loader raw_customers.'''\n"
            "    return [{'customer_id': 99}]\n"
        ),
        **node_module_files(
            "python/nodes/tasks/counts.py",
            "from sqlbuild.refs import model, source\nfrom sqlbuild.assets import asset\n\n\n"
            + task_nodes,
        ),
        **node_module_files(
            "python/nodes/assets/extracts.py",
            "from sqlbuild.assets import asset\nfrom sqlbuild.refs import model, source\n\n\n"
            + asset_nodes,
        ),
        "sql/models/orders.sql": orders_sql,
        "sql/models/order_summary.sql": (
            'MODEL (description "Test model order_summary.", '
            'materialized table);\nSELECT count(*) AS order_count FROM __ref("orders")\n'
        ),
        **duckshop_orchestration("python_node_jobs"),
        "python/nodes/tasks/reports/asset.py": (
            "from python.nodes.tasks.counts import count_orders\n"
            "from sqlbuild.assets import asset\n\n\n"
            "@asset(depends_on=count_orders)\n"
            "def report_order_count(ctx):\n"
            "    '''Test task report_order_count.'''\n"
            "    upstream = ctx.result_of(node_function=count_orders)\n"
            '    ctx.execute_sql(f"CREATE OR REPLACE TABLE main.report_order_count_result AS "\n'
            "                    f\"SELECT '{upstream.status}' AS status\")\n"
        ),
    }


_EMPTY_CURSOR_DATABASE: str = "warehouse.duckdb"
_EMPTY_CURSOR_PROJECT_TOML: str = (
    'name = "empty_cursor_inputs"\nadapter = "duckdb"\n\n'
    f'[connection]\ndatabase = "{_EMPTY_CURSOR_DATABASE}"\n'
)
_EMPTY_CURSOR_SOURCES_YML: str = dedent(
    """
    sources:
      - name: raw_payments
        description: Raw payments, one row per payment.
        schema: main
        table: raw_payments
      - name: raw_refunds
        description: Raw refunds, one row per refund.
        schema: main
        table: raw_refunds
    """
).lstrip()
_CREATE_PAYMENTS_SQL: str = (
    "CREATE TABLE main.raw_payments (payment_id INTEGER, paid_at TIMESTAMP, amount_cents INTEGER); "
    "CREATE TABLE main.raw_refunds (refund_id INTEGER, refunded_at TIMESTAMP, amount_cents INTEGER)"
)
_INSERT_PAYMENTS_SQL: str = (
    "INSERT INTO main.raw_payments VALUES "
    "(1, '2026-04-01 09:00:00', 1200), (2, '2026-04-02 10:00:00', 1650)"
)


def prepare_empty_cursor_inputs_project(*, tmp_path: Path, models: dict[str, str]) -> Path:
    """Write a project whose models read an initially empty payments source."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="empty_cursor_inputs",
        repo_files={
            "sqlbuild_project.toml": _EMPTY_CURSOR_PROJECT_TOML,
            "sql/sources/raw.yml": _EMPTY_CURSOR_SOURCES_YML,
            **models,
        },
    )
    execute_duckdb(db_path=project_dir / _EMPTY_CURSOR_DATABASE, sql=_CREATE_PAYMENTS_SQL)
    return project_dir


def execute_empty_cursor_sql(*, project_dir: Path, sql: str) -> None:
    """Run warehouse SQL against the empty-cursor-inputs project database."""

    execute_duckdb(db_path=project_dir / _EMPTY_CURSOR_DATABASE, sql=sql)


def load_empty_cursor_payments(*, project_dir: Path) -> None:
    """Load two days of payments into the source."""

    execute_empty_cursor_sql(project_dir=project_dir, sql=_INSERT_PAYMENTS_SQL)


def run_empty_cursor_command(
    *, project_dir: Path, command: tuple[str, ...]
) -> subprocess.CompletedProcess[str]:
    """Run one sqb command without colour against the project."""

    return run_sqb(command=("--no-color", *command), project_dir=project_dir)


def build_empty_cursor_project(*, project_dir: Path) -> None:
    """Run a build that must succeed."""

    result: subprocess.CompletedProcess[str] = run_empty_cursor_command(
        project_dir=project_dir, command=("build",)
    )
    assert result.returncode == 0, result.stdout + result.stderr


def prepare_emptied_cursor_project(
    *, tmp_path: Path, model_sql: str, changed_model_sql: str
) -> Path:
    """Build a model over loaded payments, then empty the source and write the next model SQL."""

    project_dir: Path = prepare_empty_cursor_inputs_project(
        tmp_path=tmp_path, models={"sql/models/daily_revenue.sql": model_sql}
    )
    load_empty_cursor_payments(project_dir=project_dir)
    build_empty_cursor_project(project_dir=project_dir)
    execute_empty_cursor_sql(project_dir=project_dir, sql="DELETE FROM main.raw_payments")
    (project_dir / "sql" / "models" / "daily_revenue.sql").write_text(
        changed_model_sql, encoding="utf-8"
    )
    return project_dir


def prepare_waiting_on_empty_input_project(*, tmp_path: Path, model_sql: str) -> Path:
    """Build over payments and refunds, then empty refunds while new payments arrive."""

    project_dir: Path = prepare_empty_cursor_inputs_project(
        tmp_path=tmp_path, models={"sql/models/daily_revenue.sql": model_sql}
    )
    execute_empty_cursor_sql(
        project_dir=project_dir,
        sql=(
            "INSERT INTO main.raw_payments VALUES (1, '2026-04-01 09:00:00', 1200); "
            "INSERT INTO main.raw_refunds VALUES (9, '2026-04-01 12:00:00', 300)"
        ),
    )
    build_empty_cursor_project(project_dir=project_dir)
    execute_empty_cursor_sql(
        project_dir=project_dir,
        sql=(
            "DELETE FROM main.raw_refunds; "
            "INSERT INTO main.raw_payments VALUES (2, '2026-04-02 10:00:00', 1650)"
        ),
    )
    return project_dir


def prepare_same_run_empty_inputs_project(
    *, tmp_path: Path, models: dict[str, str], emptying_sql: str
) -> Path:
    """Build over payments and refunds, change the data, then touch the staging views."""

    project_dir: Path = prepare_empty_cursor_inputs_project(tmp_path=tmp_path, models=models)
    execute_empty_cursor_sql(
        project_dir=project_dir,
        sql=(
            "INSERT INTO main.raw_payments VALUES (1, '2026-04-01 09:00:00', 1200); "
            "INSERT INTO main.raw_refunds VALUES (9, '2026-04-01 12:00:00', 300)"
        ),
    )
    build_empty_cursor_project(project_dir=project_dir)
    execute_empty_cursor_sql(project_dir=project_dir, sql=emptying_sql)
    view_path: Path
    for view_path in sorted((project_dir / "sql" / "models").glob("stg_*.sql")):
        view_path.write_text(
            view_path.read_text(encoding="utf-8").replace(
                "amount_cents FROM", "amount_cents * 1 AS amount_cents FROM"
            ),
            encoding="utf-8",
        )
    return project_dir


def empty_cursor_rows(*, project_dir: Path, sql: str) -> tuple[tuple[object, ...], ...]:
    """Return warehouse rows as tuples."""

    return tuple(
        tuple(row) for row in query_duckdb(db_path=project_dir / _EMPTY_CURSOR_DATABASE, sql=sql)
    )


def empty_cursor_relation_exists(*, project_dir: Path, name: str) -> bool:
    """Return whether a relation exists in the project's main schema."""

    return bool(
        empty_cursor_rows(
            project_dir=project_dir,
            sql=(
                "SELECT 1 FROM information_schema.tables "
                f"WHERE table_schema = 'main' AND table_name = '{name}'"
            ),
        )
    )


def named_json_entry(*, entries: list[dict[str, Any]], name: str) -> dict[str, Any]:
    """Return the JSON entry with the given name."""

    return {entry["name"]: entry for entry in entries}[name]


def coded_json_diagnostic(*, document: dict[str, Any], code: str) -> dict[str, Any]:
    """Return the first compile diagnostic with the given code."""

    return {item["code"]: item for item in document["diagnostics"]}[code]


def dynamic_category_project(*, tmp_path: Path, name_pattern_entry: str) -> Path:
    """Create a project pivoting order amounts into a governed dynamic column family."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="dynamic_category_amounts",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "dynamic_category_amounts"\n'
                'adapter = "duckdb"\n\n'
                "[connection]\n"
                'database = "warehouse.duckdb"\n\n'
                "[defaults]\n"
                'contract = "enforced"\n\n'
                "[rules]\n"
                'select = ["SQBRMODEL102", "SQBRCONTRACT101", "SQBRCONTRACT105", '
                '"SQBRCONTRACT106"]\n'
            ),
            "sql/models/stg_order_amounts.sql": (
                "MODEL (description 'Test model stg_order_amounts.',\n"
                "  materialized table,\n"
                "  columns (\n"
                "    customer_id (type INTEGER),\n"
                "    category (type VARCHAR),\n"
                '    amount (type "DECIMAL(12,2)"),\n'
                "  ),\n"
                ");\n"
                "SELECT CAST(1 AS INTEGER) AS customer_id, "
                "CAST('books' AS VARCHAR) AS category, "
                "CAST(10.25 AS DECIMAL(12,2)) AS amount\n"
                "UNION ALL\n"
                "SELECT CAST(1 AS INTEGER), CAST('games' AS VARCHAR), "
                "CAST(20.50 AS DECIMAL(12,2))\n"
                "UNION ALL\n"
                "SELECT CAST(2 AS INTEGER), CAST('books' AS VARCHAR), "
                "CAST(7.00 AS DECIMAL(12,2))\n"
            ),
            "sql/models/customer_category_amounts.sql": (
                "MODEL (description 'Test model customer_category_amounts.',\n"
                "  materialized table,\n"
                "  columns (customer_id (type INTEGER)),\n"
                "  dynamic_columns (\n"
                "    category_amounts (\n"
                "      pivot_column category,\n"
                "      value_column amount,\n"
                "      aggregate MAX,\n"
                '      type "DECIMAL(12,2)"' + name_pattern_entry + "\n"
                "    )\n"
                "  ),\n"
                ");\n"
                'PIVOT __ref("stg_order_amounts")\n'
                "ON category\n"
                "USING MAX(amount)\n"
                "GROUP BY customer_id\n"
            ),
        },
    )


def seed_audit_files(status_values: tuple[str, ...]) -> dict[str, str]:
    """A seed with a not_null audit and a warn-severity accepted_values audit."""

    return {
        "sqlbuild_project.toml": (
            'name = "seed_audit_rows"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
            '[connection]\ndatabase = "seed_audits.duckdb"\n\n[targets.dev]\nschema = "dev"\n'
        ),
        "sql/seeds/order_statuses.csv": "status_id,status\n1,placed\n2,shipped\n",
        "sql/seeds/order_statuses.yml": (
            "seeds:\n"
            "  - name: order_statuses\n"
            "    description: Order statuses.\n"
            "    columns:\n"
            "      - name: status_id\n"
            "        type: BIGINT\n"
            "        audits: [not_null]\n"
            "      - name: status\n"
            "        type: VARCHAR\n"
            "        audits:\n"
            "          - accepted_values:\n"
            f"              values: [{', '.join(status_values)}]\n"
            "              severity: warn\n"
        ),
    }


def order_totals_model_sql(*, materialized: str) -> str:
    """One order totals model with the given materialization."""

    return (
        f"MODEL (description 'Order totals.', materialized {materialized});\n\n"
        "SELECT 1 AS order_id, 250 AS total_cents\n"
    )


def target_concurrency_project_files(
    *, target_concurrency: str, local_settings: str
) -> dict[str, str]:
    """A DuckDB project with `[settings] concurrency = 2` and a `ci` target with extra lines."""

    return {
        "sqlbuild_project.toml": (
            'name = "target_concurrency"\n'
            'adapter = "duckdb"\n'
            'default_target = "dev"\n\n'
            "[connection]\n"
            'database = "warehouse.duckdb"\n\n'
            "[settings]\n"
            "concurrency = 2\n\n"
            "[targets.dev]\n"
            'schema = "main"\n\n'
            "[targets.ci]\n"
            'schema = "main"\n'
            f"{target_concurrency}"
        ),
        "sqlbuild_local.toml": local_settings,
        "sql/seeds/products.csv": "product_id\n1\n2\n",
        "sql/seeds/products.yml": (
            "seeds:\n"
            "  - name: products\n"
            "    description: Products.\n"
            "    columns:\n"
            "      - name: product_id\n"
            "        type: BIGINT\n"
        ),
        "sql/models/orders.sql": (
            "MODEL (description 'Orders.', materialized table);\n\nSELECT 1 AS order_id\n"
        ),
    }


def target_concurrency_microbatch_files() -> dict[str, str]:
    """A project whose `ci` target raises concurrency above `[settings]` for a microbatch model."""

    return {
        "sqlbuild_project.toml": (
            'name = "target_microbatch"\n'
            'adapter = "duckdb"\n'
            'default_target = "dev"\n\n'
            "[connection]\n"
            'database = "warehouse.duckdb"\n\n'
            "[settings]\n"
            "concurrency = 1\n"
            "microbatch_concurrency = true\n\n"
            "[targets.dev]\n"
            'schema = "main"\n\n'
            "[targets.ci]\n"
            'schema = "main"\n'
            "concurrency = 3\n"
        ),
        "sql/sources/raw.yml": (
            "sources:\n"
            "  - name: raw_events\n"
            "    description: Raw events.\n"
            "    schema: main\n"
            "    table: raw_events\n"
        ),
        "sql/models/orders.sql": (
            'MODEL (description "Orders.",\n'
            "  materialized incremental,\n"
            "  incremental_strategy delete_insert,\n"
            "  incremental_mode microbatch,\n"
            "  microbatch_strategy watermark,\n"
            "  cursor_watermark_mode all,\n"
            "  cursor event_time,\n"
            "  cursor_type timestamp,\n"
            "  cursor_grain hour,\n"
            "  cursor_inputs (raw_events (column event_time, roles [filter, watermark])),\n"
            "  batch_size 1h,\n"
            "  batch_concurrency 3,\n"
            ");\n\n"
            'SELECT id, event_time FROM __source("raw_events")\n'
            "WHERE event_time >= __cursor_start() AND event_time < __cursor_end()\n"
        ),
    }


OFFSET_CURSOR_START_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/offset_cursor_start"
# Each offset cursor_start model's event IDs after both builds, in time order.
OFFSET_CURSOR_START_IDS: dict[str, tuple[int, ...]] = {
    "events_from_eight_utc": (22, 23, 4),
    "events_from_seven_utc": (3, 3, 21, 22, 23, 4),
}


def offset_cursor_start_builds(
    *, project_dir: Path, project_toml: str
) -> tuple[subprocess.CompletedProcess[str], subprocess.CompletedProcess[str]]:
    """Build the offset cursor_start fixture, add the later events, and build it again."""

    shutil.copytree(
        OFFSET_CURSOR_START_FIXTURE, project_dir, ignore=shutil.ignore_patterns("README.md")
    )
    (project_dir / "sqlbuild_project.toml").write_text(project_toml, encoding="utf-8")
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    (project_dir / "sql" / "seeds" / "raw_events.csv").write_text(
        OFFSET_CURSOR_START_LATER_EVENTS, encoding="utf-8"
    )
    return first, run_sqb(command=("--no-color", "build"), project_dir=project_dir)


CHANGED_BUILDS_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/changed_builds"
CHANGED_BUILDS_UDF_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/changed_builds_udf"
CHANGED_BUILDS_UNQUALIFIED_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/changed_builds_unqualified"
)
CHANGED_BUILDS_REACH_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/changed_builds_reach"
)
CHANGED_BUILDS_READ_SIDE_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/changed_builds_read_side"
)
CHANGED_BUILDS_HELD_BACK_READ_SIDE_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/changed_builds_held_back_read_side"
)
CHANGED_BUILDS_TWO_UP_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/changed_builds_two_up"
)
CHANGED_BUILDS_AUDITS_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/changed_builds_audits"
)
CHANGED_BUILDS_AUDITS_NO_ROWS_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/changed_builds_audits_no_rows"
)
# Counts new source data too, so a build follows consumed inputs alone, whatever the defaults.
CHANGED_ANY: str = "--changed=definition,source_data"
CHANGED_BUILDS_FAILED_BUILD_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/changed_builds_failed_build"
)
CHANGED_ORDER_SKEW_SECONDS: float = 5.2
_CHANGED_PROGRESS_PATTERN: re.Pattern[str] = re.compile(
    r"^\s+\d+/\d+\s+\S+\s+(\S+)(?:\s+\(\S+\))?\s+OK\b", re.MULTILINE
)
_CHANGED_FAILING_FILTER: str = "WHERE CAST('not a number' AS INTEGER) > 0\n"
_CHANGED_SLOW_ORDER_LOG: str = (
    "MODEL (\n"
    '  description "The append log over a long synthetic scan.",\n'
    "  materialized incremental,\n"
    "  incremental_strategy append,\n"
    "  cursor load_id,\n"
    "  cursor_type integer,\n"
    ");\n\n"
    "WITH {scan}\n"
    "SELECT DISTINCT o.order_id, o.customer_id, o.load_id\n"
    'FROM __source("raw_orders") AS o\n'
    "CROSS JOIN scan\n"
)
_CHANGED_SLOW_MODEL: str = (
    'MODEL (description "Order totals over a long synthetic scan.", materialized table);\n'
    "WITH {scan}\n"
    "SELECT o.customer_id, count(*) AS weight\n"
    'FROM __ref("stg_orders") AS o\n'
    "CROSS JOIN scan\n"
    "GROUP BY o.customer_id\n"
)


def _duckdb_rows(path: Path, sql: str) -> list[tuple[object, ...]]:
    with duckdb.connect(str(path)) as connection:
        return connection.execute(sql).fetchall()


def _sqlite_rows(path: Path, sql: str) -> list[tuple[object, ...]]:
    with closing(sqlite3.connect(path)) as connection, connection:
        return connection.execute(sql).fetchall()


DUCKDB_CHANGED: ChangedWarehouse = ChangedWarehouse(
    name="duckdb",
    project_toml=(
        'name = "changed_builds"\nadapter = "duckdb"\n\n[connection]\ndatabase = "shop.duckdb"\n'
    ),
    warehouse_file="shop.duckdb",
    raw_tables_sql=(
        "CREATE SCHEMA raw",
        "CREATE TABLE raw.orders AS SELECT 1 AS order_id, 1 AS customer_id, 1 AS load_id",
        "CREATE TABLE raw.customers AS SELECT 1 AS customer_id, 1 AS load_id",
    ),
    consumption_table="main._sqlbuild_consumption",
    orders_table="raw.orders",
    customers_table="raw.customers",
    slow_scan_cte="scan AS (SELECT r.range AS i FROM range(4000000000) AS r)",
    execute=_duckdb_rows,
)
SQLITE_CHANGED: ChangedWarehouse = ChangedWarehouse(
    name="sqlite",
    project_toml=(
        'name = "changed_builds"\nadapter = "sqlite"\n\n'
        '[connection]\npath = "shop.sqlite"\n\n[targets.dev]\nschema = "main"\n'
    ),
    warehouse_file="shop.sqlite",
    raw_tables_sql=(
        "CREATE TABLE raw__orders (order_id INTEGER, customer_id INTEGER, load_id INTEGER)",
        "INSERT INTO raw__orders VALUES (1, 1, 1)",
        "CREATE TABLE raw__customers (customer_id INTEGER, load_id INTEGER)",
        "INSERT INTO raw__customers VALUES (1, 1)",
    ),
    consumption_table="_sqlbuild_consumption",
    orders_table="raw__orders",
    customers_table="raw__customers",
    slow_scan_cte=(
        "RECURSIVE scan(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM scan WHERE i < 30000000)"
    ),
    execute=_sqlite_rows,
)


def prepare_changed_project(*, tmp_path: Path, warehouse: ChangedWarehouse) -> Path:
    """The DuckShop changed-builds edge case on `warehouse`, with its raw tables loaded."""

    files: dict[str, str] = {
        path.relative_to(CHANGED_BUILDS_FIXTURE).as_posix(): path.read_text(encoding="utf-8")
        for path in sorted(CHANGED_BUILDS_FIXTURE.glob("sql/*/*"))
    }
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="changed_builds",
        repo_files=files | {"sqlbuild_project.toml": warehouse.project_toml},
    )
    for sql in warehouse.raw_tables_sql:
        warehouse.execute(project_dir / warehouse.warehouse_file, sql)
    return project_dir


def add_changed_overlay(project_dir: Path, fixture: Path) -> None:
    """Overlay one of the DuckShop changed-builds cases on the base case."""

    for path in (
        *fixture.rglob("*.sql"),
        *fixture.rglob("*.py"),
        *fixture.rglob("*.toml"),
        *fixture.rglob("*.yml"),
    ):
        destination: Path = project_dir / path.relative_to(fixture)
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(path.read_text(encoding="utf-8"), encoding="utf-8")


def run_changed_build(project_dir: Path, arguments: tuple[str, ...]) -> frozenset[str]:
    """Wait out the order skew, build successfully, and return the models and seeds written."""

    return changed_build_output(project_dir, arguments)[0]


def changed_plan_runs(project_dir: Path, arguments: tuple[str, ...]) -> dict[str, str]:
    """Plan with `arguments` and return each model `--changed` would run with its reason."""

    plan: subprocess.CompletedProcess[str] = run_sqb(
        command=("plan", "--json", *arguments), project_dir=project_dir
    )
    assert plan.returncode == 0, plan.stdout + plan.stderr
    return {
        run["node"].removeprefix("model:"): run["reason"]
        for run in json.loads(plan.stdout)["changed"]["runs"]
    }


def changed_build_output(
    project_dir: Path, arguments: tuple[str, ...]
) -> tuple[frozenset[str], str]:
    """Wait out the order skew, build successfully, and return what it wrote and its output."""

    time.sleep(CHANGED_ORDER_SKEW_SECONDS)
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", *arguments), project_dir=project_dir
    )
    assert result.returncode == 0, result.stdout + result.stderr
    return frozenset(_CHANGED_PROGRESS_PATTERN.findall(result.stdout)), result.stdout


def apply_changed_step(
    project_dir: Path, warehouse: ChangedWarehouse, step: ChangedBuildStep
) -> None:
    """Apply one step's warehouse statements and project edits."""

    for sql in step.warehouse_sql:
        warehouse.execute(project_dir / warehouse.warehouse_file, sql)
    for relative_path, contents in step.project_files.items():
        (project_dir / relative_path).write_text(contents, encoding="utf-8")


def kill_changed_build_mid_write(
    project_dir: Path, warehouse: ChangedWarehouse
) -> tuple[frozenset[str], list[tuple[object, ...]]]:
    """Kill a build while a slow model writes; return what it finished and the slow model's rows."""

    slow_model: Path = project_dir / "sql/models/order_weights.sql"
    slow_model.write_text(
        _CHANGED_SLOW_MODEL.format(scan=warehouse.slow_scan_cte), encoding="utf-8"
    )
    output: str = _kill_build_once_started(project_dir, "order_weights")
    slow_model.unlink()
    rows: list[tuple[object, ...]] = warehouse.execute(
        project_dir / warehouse.warehouse_file,
        f"SELECT node_name, phase FROM {warehouse.consumption_table} "
        "WHERE node_name = 'order_weights'",
    )
    return frozenset(_CHANGED_PROGRESS_PATTERN.findall(output)), rows


def _kill_build_once_started(project_dir: Path, model: str) -> str:
    """Wait out the order skew, then kill a build while `model` writes; return its output."""

    time.sleep(CHANGED_ORDER_SKEW_SECONDS)
    build: subprocess.Popen[str] = subprocess.Popen(
        (
            str(REPO_ROOT / ".venv/bin/sqb"),
            "--no-color",
            "--project-dir",
            str(project_dir),
            "build",
            "--concurrency",
            "1",
        ),
        cwd=REPO_ROOT,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    assert build.stdout is not None
    output: str = "".join(takewhile(lambda line: f"{model} START" not in line, build.stdout))
    time.sleep(0.5)
    build.send_signal(signal.SIGKILL)
    build.wait(timeout=30)
    build.stdout.close()
    return output


def changed_build_now(project_dir: Path, arguments: tuple[str, ...]) -> tuple[int, frozenset[str]]:
    """Build at once, within the order skew; return its exit code and what it wrote."""

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", *arguments), project_dir=project_dir
    )
    return result.returncode, frozenset(_CHANGED_PROGRESS_PATTERN.findall(result.stdout))


def _consumption_phases(project_dir: Path, warehouse: ChangedWarehouse, node: str) -> list[str]:
    rows: list[tuple[object, ...]] = warehouse.execute(
        project_dir / warehouse.warehouse_file,
        f"SELECT phase FROM {warehouse.consumption_table} "
        f"WHERE node_name = '{node}' ORDER BY phase",
    )
    return [str(row[0]) for row in rows]


def _appended_rows(project_dir: Path, warehouse: ChangedWarehouse) -> int:
    table: str = warehouse.consumption_table.replace("_sqlbuild_consumption", "order_log")
    rows: list[tuple[object, ...]] = warehouse.execute(
        project_dir / warehouse.warehouse_file, f"SELECT count(*) FROM {table}"
    )
    return int(str(rows[0][0]))


def changed_failed_build_outcome(
    project_dir: Path,
    warehouse: ChangedWarehouse,
    repair_arguments: tuple[str, ...] = ("--changed",),
) -> ChangedFailedBuildOutcome:
    """Fail the append log while revising its downstream, repair it, then build `--changed`."""

    order_log: Path = project_dir / "sql/models/order_log.sql"
    totals: Path = project_dir / "sql/models/order_log_totals.sql"
    working: str = order_log.read_text(encoding="utf-8")
    order_log.write_text(working + _CHANGED_FAILING_FILTER, encoding="utf-8")
    totals.write_text(
        totals.read_text(encoding="utf-8").replace("count(*)", "count(order_id)"),
        encoding="utf-8",
    )
    time.sleep(CHANGED_ORDER_SKEW_SECONDS)
    failed: tuple[int, frozenset[str]] = changed_build_now(project_dir, ("--changed",))
    order_log.write_text(working, encoding="utf-8")
    repaired: tuple[int, frozenset[str]] = changed_build_now(project_dir, repair_arguments)
    repaired_rows: int = _appended_rows(project_dir, warehouse)
    again: tuple[int, frozenset[str]] = changed_build_now(project_dir, ("--changed",))
    return ChangedFailedBuildOutcome(
        failed=failed,
        repaired=repaired,
        again=again,
        appended_rows=(repaired_rows, _appended_rows(project_dir, warehouse)),
        phases={
            node: _consumption_phases(project_dir, warehouse, node)
            for node in ("order_log", "order_log_totals")
        },
    )


def changed_in_flight_outcome(
    project_dir: Path, warehouse: ChangedWarehouse
) -> ChangedInFlightOutcome:
    """Kill a build while the append log writes, then build it and downstream with `--changed`."""

    order_log: Path = project_dir / "sql/models/order_log.sql"
    working: str = order_log.read_text(encoding="utf-8")
    order_log.write_text(
        _CHANGED_SLOW_ORDER_LOG.format(scan=warehouse.slow_scan_cte), encoding="utf-8"
    )
    _kill_build_once_started(project_dir, "order_log")
    for sql in warehouse.after_kill_sql:
        warehouse.execute(project_dir / warehouse.warehouse_file, sql)
    order_log.write_text(working, encoding="utf-8")
    killed: list[str] = _consumption_phases(project_dir, warehouse, "order_log")
    ran: frozenset[str] = changed_build_now(project_dir, ("--changed", "--select", "order_log+"))[1]
    return ChangedInFlightOutcome(
        killed=killed,
        ran=ran,
        phases=_consumption_phases(project_dir, warehouse, "order_log"),
    )


def changed_build_steps(warehouse: ChangedWarehouse) -> tuple[ChangedBuildStep, ...]:
    """Mutations and builds whose `--changed` run sets follow from consumed inputs alone."""

    return (
        ChangedBuildStep("first --changed build", (), {}, (CHANGED_ANY,)),
        ChangedBuildStep("nothing changed", (), {}, (CHANGED_ANY,)),
        ChangedBuildStep(
            "a new order",
            (f"INSERT INTO {warehouse.orders_table} VALUES (2, 1, 2)",),
            {},
            (CHANGED_ANY,),
        ),
        ChangedBuildStep(
            "a definition change",
            (),
            {
                "sql/models/stg_customers.sql": (
                    'MODEL (description "Staged customers.", materialized table);\n'
                    'SELECT customer_id FROM __source("raw_customers") WHERE customer_id > 0\n'
                )
            },
            (CHANGED_ANY,),
        ),
        ChangedBuildStep(
            "a stale unselected upstream",
            (f"INSERT INTO {warehouse.customers_table} VALUES (2, 2)",),
            {},
            (CHANGED_ANY, "--select", "customer_orders"),
        ),
        ChangedBuildStep(
            "the upstream is still stale", (), {}, (CHANGED_ANY, "--select", "customer_orders")
        ),
        ChangedBuildStep("building the whole selection", (), {}, (CHANGED_ANY,)),
        ChangedBuildStep("a plain build", (), {}, ()),
        ChangedBuildStep("after the plain build", (), {}, (CHANGED_ANY,)),
        ChangedBuildStep("full refresh", (), {}, (CHANGED_ANY, "--full-refresh")),
    )


ALLOW_ROUND_TRIPS: str = "\n[settings]\nallow_warehouse_round_trips = true\n"
SCORING_TASK: str = (
    '    relation = ctx.relation(model("orders"))\n'
    '    rows = ctx.query(f"SELECT order_id FROM {relation} ORDER BY order_id").fetchall()\n'
    '    return ctx.result(payload={"scores": [[row[0], row[0] * 10] for row in rows]})\n'
)
FAILING_SCORING_TASK: str = '    raise RuntimeError("partner service unavailable")\n'


ROUND_TRIP_FIXTURE: Path = Path("benchmarks/duckshop/edge_cases/loaders/round_trip")
_TWO_GATE_LOADER: str = (
    "from sqlbuild.loaders import loader\n\n"
    "from python.nodes.tasks.ranking import rank_orders\n"
    "from python.nodes.tasks.scoring.asset import score_orders\n\n\n"
    "@loader(write_strategy='replace', depends_on=[score_orders, rank_orders])\n"
    "def partner_scores(ctx):\n"
    '    """Load the scores the partner returned."""\n'
    "    result = ctx.result_of(node_function=score_orders)\n"
    '    return [{"order_id": o, "score": s} for o, s in result.payload["scores"]]\n'
)


def round_trip_project_files(*, project_settings: str, task_body: str) -> dict[str, str]:
    """DuckShop's round trip: orders -> score task -> partner loader -> source -> scored_orders."""

    project: Path = ROUND_TRIP_FIXTURE / "project"
    files: dict[str, str] = {
        path.relative_to(project).as_posix(): path.read_text()
        for path in sorted(
            [*project.rglob("*.py"), *project.rglob("*.sql"), *project.rglob("*.yml")]
        )
    }
    assert SCORING_TASK in files["python/nodes/tasks/scoring/asset.py"]
    files["python/nodes/tasks/scoring/asset.py"] = files[
        "python/nodes/tasks/scoring/asset.py"
    ].replace(SCORING_TASK, task_body)
    return {
        "sqlbuild_project.toml": (
            'name = "partner_scoring"\n'
            'adapter = "duckdb"\n'
            'default_target = "dev"\n\n'
            "[connections.local]\n"
            'database = "scoring.duckdb"\n\n'
            "[targets.dev]\n"
            'connection = "local"\n'
            'schema = "main"\n' + project_settings
        ),
        **files,
    }


def round_trip_refusal(name: str) -> str:
    """One of DuckShop's round-trip refusal variants, such as `cycle_task.py`."""

    return (ROUND_TRIP_FIXTURE / "refusals" / name).read_text()


def round_trip_variant(variant: str, files: dict[str, str]) -> dict[str, str]:
    """DuckShop's round-trip `variant` files, keyed by where each goes in the project."""

    return {
        target: (ROUND_TRIP_FIXTURE / "variants" / variant / name).read_text()
        for target, name in files.items()
    }


def scoring_task_files(body: str) -> dict[str, str]:
    """The round trip's score task with `body`, keyed by where it goes in the project."""

    path: str = "python/nodes/tasks/scoring/asset.py"
    return {
        path: round_trip_project_files(project_settings=ALLOW_ROUND_TRIPS, task_body=body)[path]
    }


def ranking_task_files(body: str) -> dict[str, str]:
    """A second task gating the partner loader, with `body`, and the loader depending on both."""

    return {
        **node_module_files(
            "python/nodes/tasks/ranking.py",
            "from sqlbuild.refs import model\n"
            "from sqlbuild.assets import asset\n\n\n"
            '@asset(depends_on=model("orders"))\n'
            "def rank_orders(ctx):\n"
            '    """Rank the orders for the partner."""\n' + body,
        ),
        "python/nodes/loaders/partner/loader.py": _TWO_GATE_LOADER,
    }


def build_round_trip_project(
    *, tmp_path: Path, test_case: WarehouseRoundTripE2ETestCase
) -> tuple[Path, str]:
    """Build the round-trip project once, check its output, and return its database and output."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="partner_scoring",
        repo_files=round_trip_project_files(
            project_settings=test_case.project_settings, task_body=test_case.task_body
        ),
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    output: str = result.stdout + result.stderr
    assert result.returncode == test_case.expected_exit_code, output
    positions: list[int] = [output.find(line) for line in test_case.expected_output_order]
    assert all(position >= 0 for position in positions), output
    assert positions == sorted(positions), output
    assert all(fragment in output for fragment in test_case.expected_output_fragments), output
    return project_dir / "scoring.duckdb", output


# ---- builds that ignore audit failures ----

IGNORED_AUDITS_DATABASE: str = "shop.duckdb"
_IGNORED_AUDITS_PROJECT_TOML: str = (
    'name = "ignored_audits"\nadapter = "duckdb"\n\n'
    f'[connection]\ndatabase = "{IGNORED_AUDITS_DATABASE}"\n'
)
_EXPRESSION_AUDIT: str = "AUDIT ();\n\nSELECT * FROM @relation WHERE NOT (@expression)\n"
_RAW_ORDERS_SQL: str = (
    "CREATE TABLE main.raw_orders AS SELECT * FROM (VALUES (1, 100), (2, 200)) t(id, amount_cents)"
)
# A table whose final audit fails, and a model that reads it.
STAGED_AUDIT_FILES: dict[str, str] = {
    "sql/audits/generic/expression_is_true.sql": _EXPRESSION_AUDIT,
    "sql/models/daily.sql": (
        "MODEL (description 'Daily totals.', materialized table, audits [expression_is_true "
        '(name "total_is_negative", expression "total_cents < 0", severity error)]);\n\n'
        "SELECT 1 AS day, 300 AS total_cents\n"
    ),
    "sql/models/daily_summary.sql": (
        "MODEL (description 'Reads daily.', materialized table);\n\n"
        'SELECT day FROM __ref("daily")\n'
    ),
}
# An incremental model whose delta audit fails, over one row it already holds.
INCREMENTAL_AUDIT_FILES: dict[str, str] = {
    "sql/audits/generic/expression_is_true.sql": _EXPRESSION_AUDIT,
    "sql/sources/raw.yml": (
        "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
        "    schema: main\n    table: raw_orders\n"
    ),
    "sql/models/orders.sql": (
        "MODEL (description 'Orders.', materialized incremental, incremental_strategy merge, "
        'unique_key [id], audits [expression_is_true (name "amount_is_negative", '
        'expression "amount_cents < 0", severity error, run_scope delta_and_final)]);\n\n'
        'SELECT id, amount_cents FROM __source("raw_orders")\n'
    ),
}
INCREMENTAL_AUDIT_SEED_SQL: str = (
    f"{_RAW_ORDERS_SQL}; CREATE TABLE main.orders AS SELECT 0 AS id, 50 AS amount_cents"
)
# A source whose audit fails, and a model that reads it.
SOURCE_AUDIT_FILES: dict[str, str] = {
    "sql/audits/generic/expression_is_true.sql": _EXPRESSION_AUDIT,
    "sql/sources/raw.yml": (
        "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
        "    schema: main\n    table: raw_orders\n    audits:\n"
        "      - expression_is_true:\n          name: raw_amount_is_negative\n"
        '          expression: "amount_cents < 0"\n          severity: error\n'
    ),
    "sql/models/order_count.sql": (
        "MODEL (description 'Reads raw orders.', materialized table);\n\n"
        'SELECT count(*) AS order_count FROM __source("raw_orders")\n'
    ),
}
SOURCE_AUDIT_SEED_SQL: str = _RAW_ORDERS_SQL


def ignored_audits_project(
    tmp_path: Path, files: dict[str, str], seed_sql: str, settings_toml: str
) -> Path:
    """A DuckDB project of `files`, `settings_toml` after its connection, its warehouse seeded."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="ignored_audits",
        repo_files={"sqlbuild_project.toml": _IGNORED_AUDITS_PROJECT_TOML + settings_toml, **files},
    )
    execute_duckdb(db_path=project_dir / IGNORED_AUDITS_DATABASE, sql=seed_sql)
    return project_dir


def warehouse_table_rows(db_path: Path) -> dict[str, int]:
    """Each project table in `main` with its row count, leaving out SQLBuild's own state tables."""

    names: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT table_name FROM information_schema.tables WHERE table_schema = 'main' "
            "AND table_name NOT LIKE '\\_sqlbuild%' ESCAPE '\\' ORDER BY table_name"
        ),
    )
    return {str(name): row_count(db_path=db_path, table_name=str(name)) for (name,) in names}


def recorded_audit_outcomes(db_path: Path) -> tuple[tuple[str, str, bool], ...]:
    """Each stored audit result's name, outcome and whether its build ignored it, by name."""

    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT audit_name, outcome, "
            "coalesce(json_extract(metadata_json, '$.ignored')::BOOLEAN, false) "
            "FROM main._sqlbuild_audit_results ORDER BY audit_name, run_scope_phase"
        ),
    )
    return tuple((str(name), str(outcome), bool(ignored)) for name, outcome, ignored in rows)


def node_result_source_yml(location: str) -> str:
    """A managed `raw_orders` source at `location`, for node result location tests."""

    return (
        "sources:\n  - name: raw_orders\n    description: Raw orders.\n"
        f"    managed: true\n{location}"
        "    columns:\n      - name: order_id\n        type: BIGINT\n"
    )


def node_result_project(*, tmp_path: Path, target_lines: str, files: dict[str, str]) -> Path:
    """A DuckDB orders project whose `dev` target has `target_lines`, plus `files`."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="orders",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "orders"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
                '[connection]\ndatabase = "dev.duckdb"\n\n'
                f'[defaults]\ndatabase = "dev"\nschema = "mart"\n\n[targets.dev]\n{target_lines}'
            ),
            "sql/models/orders.sql": (
                "MODEL (description 'Orders.', materialized table);\n\n"
                'SELECT order_id FROM __source("raw_orders")\n'
            ),
        }
        | files,
    )


def node_results_in(*, db_path: Path, schema: str, node_type: str) -> list[tuple[str, str, str]]:
    """`(node_name, run_id, payload_json_b64)` of one node type's results in `schema`."""

    return query_duckdb(
        db_path=db_path,
        sql=(
            f"SELECT node_name, run_id, payload_json_b64 FROM {schema}._sqlbuild_node_results "
            f"WHERE node_type = '{node_type}' ORDER BY node_name"
        ),
    )


def picked_plan_fields(row: dict[str, Any], keys: tuple[str, ...]) -> dict[str, Any]:
    """The given keys of one plan JSON row."""
    return {key: row.get(key) for key in keys}


def window_floor_event_dates(project_dir: Path, model: str) -> tuple[str, ...]:
    """The event dates a model holds, in order."""
    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "events.duckdb",
        sql=f"SELECT event_date FROM main.{model} ORDER BY event_date",
    )
    return tuple(str(row[0]) for row in rows)


_BLOCKED_ASSET: str = '''\
import pathlib
import time

from sqlbuild.assets import AssetContext, asset

RELEASE = pathlib.Path({release!r})


@asset(tags=["steps"])
def stream_steps(ctx: AssetContext):
    """Log the first step, then wait until the test lets the asset finish."""
    ctx.log.info("step 1 of 2")
    deadline = time.monotonic() + 60
    while not RELEASE.exists():
        if time.monotonic() > deadline:
            raise TimeoutError("the test never released the asset")
        time.sleep(0.05)
    ctx.log.info("step 2 of 2")
'''


def blocked_asset_project(tmp_path: Path) -> tuple[Path, Path]:
    """A DuckDB project whose asset logs a step and waits for the returned release file."""

    release: Path = tmp_path / "release"
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="live_logs",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "live_logs"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "warehouse.duckdb"\n'
            ),
            "sql/models/orders.sql": 'MODEL (description "Orders.");\nSELECT 1 AS amount\n',
            **node_module_files(
                "python/nodes/steps.py", _BLOCKED_ASSET.format(release=str(release))
            ),
        },
    )
    return project_dir, release


def build_until_line(project_dir: Path, release: Path, line: str) -> BlockedAssetBuild:
    """Build, reading the output until `line` shows, then release the asset and let it finish."""

    build: subprocess.Popen[str] = subprocess.Popen(
        (
            str(REPO_ROOT / ".venv/bin/sqb"),
            "--no-color",
            "--project-dir",
            str(project_dir),
            "build",
        ),
        cwd=REPO_ROOT,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    watchdog: threading.Timer = threading.Timer(120, build.kill)
    watchdog.start()
    assert build.stdout is not None
    before: list[str] = []
    shown_before_release: bool = any(
        before.append(printed) or line in printed for printed in build.stdout
    )
    release.touch()
    after: str = build.stdout.read()
    returncode: int = build.wait(timeout=60)
    watchdog.cancel()
    build.stdout.close()
    return BlockedAssetBuild(
        shown_before_release=shown_before_release,
        output="".join(before) + after,
        returncode=returncode,
    )


def rolling_window_seed(today: date, value: int) -> str:
    """One event a day from a week ago through tomorrow, each holding `value`."""

    days: str = "".join(
        f"{today - timedelta(days=offset)},{value}\n" for offset in range(7, -2, -1)
    )
    return "event_date,value\n" + days


def rolling_window_project_files(model: str, seed: str) -> dict[str, str]:
    """A DuckDB project with an events seed and the daily_events model."""

    return {
        "sqlbuild_project.toml": 'name = "rolling_events"\nadapter = "duckdb"\n\n'
        '[connection]\ndatabase = "events.duckdb"\n',
        "sql/seeds/seeds.yml": (
            "seeds:\n- name: events\n  description: Daily events.\n  columns:\n"
            "  - name: event_date\n    type: DATE\n  - name: value\n    type: INTEGER\n"
        ),
        "sql/seeds/events.csv": seed,
        "sql/models/daily_events.sql": model + "\n",
    }


def pinned_clock_seed(day_zero: date, value: int) -> str:
    """One event a day from a week before `day_zero` to five days after, each holding `value`."""

    days: str = "".join(f"{day_zero + timedelta(days=offset)},{value}\n" for offset in range(-7, 6))
    return "event_date,value\n" + days


PINNED_CLOCK_ENV: str = "SQLBUILD_E2E_PINNED_CLOCK"


def write_pinned_clock_plugin(*, directory: Path) -> None:
    """A startup hook that makes `datetime.now()` return the ISO time in `PINNED_CLOCK_ENV`."""

    directory.mkdir(parents=True, exist_ok=True)
    (directory / "sitecustomize.py").write_text(
        dedent(
            f"""
            import datetime
            import os

            _real = datetime.datetime
            _pinned = _real.fromisoformat(os.environ["{PINNED_CLOCK_ENV}"])


            class _AnyDatetime(type):
                def __instancecheck__(cls, value):
                    return isinstance(value, _real)

                def __subclasscheck__(cls, subclass):
                    return issubclass(subclass, _real)


            class _PinnedDatetime(_real, metaclass=_AnyDatetime):
                @classmethod
                def now(cls, tz=None):
                    return _pinned.astimezone(tz) if tz else _pinned.replace(tzinfo=None)


            datetime.datetime = _PinnedDatetime
            """
        ).lstrip(),
        encoding="utf-8",
    )


WATERMARK_EVENT_HOURS: tuple[int, ...] = (0, 12)

WATERMARK_EVENT_READS: dict[str, str] = {"seed": '__seed("events")', "source": '__source("events")'}

WATERMARK_EVENT_DECLARATIONS: dict[str, dict[str, str]] = {
    "seed": {
        "sql/seeds/seeds.yml": (
            "seeds:\n- name: events\n  description: Timestamped events.\n  columns:\n"
            "  - name: event_time\n    type: TIMESTAMP\n  - name: value\n    type: INTEGER\n"
        )
    },
    "source": {
        "sql/sources/raw.yml": (
            "sources:\n  - name: events\n    description: Timestamped events.\n"
            "    schema: main\n    table: events\n"
        )
    },
}


def watermark_ended_periods_project_files(
    *, input_kind: str, options: str, cursor_start: date
) -> dict[str, str]:
    """A DuckDB project whose daily watermark model reads timestamped seed or source events."""

    model: str = (
        "MODEL (\n"
        '  description "Events by event day, loaded as their inputs report them",\n'
        "  materialized incremental,\n"
        "  incremental_strategy delete_insert,\n"
        "  incremental_mode microbatch,\n"
        "  microbatch_strategy watermark,\n"
        "  cursor_watermark_mode all,\n"
        "  cursor event_time,\n"
        "  cursor_type timestamp,\n"
        "  cursor_grain day,\n"
        f"  cursor_start '{cursor_start}',\n"
        "  cursor_inputs (events (column event_time, roles [filter, watermark])),\n"
        f"  batch_size 1d,\n  lookback 1d,{options}\n"
        ");\n\n"
        f"SELECT event_time, value\nFROM {WATERMARK_EVENT_READS[input_kind]}\n"
    )
    return {
        "sqlbuild_project.toml": 'name = "watermark_events"\nadapter = "duckdb"\n\n'
        '[connection]\ndatabase = "events.duckdb"\n',
        **WATERMARK_EVENT_DECLARATIONS[input_kind],
        "sql/models/daily_events.sql": model,
    }


def _write_watermark_seed(project_dir: Path, rows: list[tuple[datetime, int]]) -> None:
    (project_dir / "sql/seeds/events.csv").write_text(
        "event_time,value\n" + "".join(f"{time},{value}\n" for time, value in rows)
    )


def _write_watermark_source(project_dir: Path, rows: list[tuple[datetime, int]]) -> None:
    with closing(duckdb.connect(str(project_dir / "events.duckdb"))) as connection:
        connection.execute(
            "CREATE OR REPLACE TABLE main.events (event_time TIMESTAMP, value INTEGER)"
        )
        connection.executemany("INSERT INTO main.events VALUES (?, ?)", rows)


WATERMARK_EVENT_WRITERS: dict[str, Callable[[Path, list[tuple[datetime, int]]], None]] = {
    "seed": _write_watermark_seed,
    "source": _write_watermark_source,
}


def write_watermark_events(
    *, project_dir: Path, input_kind: str, day_zero: date, clock: datetime, value: int
) -> None:
    """Write events at each `WATERMARK_EVENT_HOURS` from a week before `day_zero` to `clock`."""

    times: list[datetime] = [
        datetime.combine(day_zero + timedelta(days=offset), datetime.min.time()).replace(hour=hour)
        for offset, hour in product(
            range(-7, (clock.date() - day_zero).days + 1), WATERMARK_EVENT_HOURS
        )
    ]
    WATERMARK_EVENT_WRITERS[input_kind](
        project_dir, [(time, value) for time in takewhile(lambda time: time <= clock, times)]
    )


def watermark_day_rows(project_dir: Path, day_zero: date) -> dict[int, tuple[int, int]]:
    """The watermark model's (rows, value) per event day, keyed by days after `day_zero`."""

    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "events.duckdb",
        sql=(
            "SELECT CAST(event_time AS DATE), count(*), max(value) FROM main.daily_events "
            "GROUP BY 1 ORDER BY 1"
        ),
    )
    return {(row[0] - day_zero).days: (row[1], row[2]) for row in rows}


WATERMARK_INPUT_KINDS: tuple[str, ...] = ("seed", "source")


def watermark_rows_after_each_build(
    *, test_case: WatermarkEndedPeriodsTestCase, input_kind: str, tmp_path: Path
) -> tuple[dict[int, tuple[int, int]], ...]:
    """The watermark model's days after each build of `test_case`, from `input_kind` events."""

    day_zero: date = datetime.now(UTC).date() - timedelta(days=10)
    plugin_dir: Path = tmp_path / "clock"
    write_pinned_clock_plugin(directory=plugin_dir)
    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="watermark_events",
        repo_files=watermark_ended_periods_project_files(
            input_kind=input_kind,
            options=test_case.options,
            cursor_start=day_zero + timedelta(days=test_case.cursor_start_day),
        ),
    )

    rows_after_each_build: list[dict[int, tuple[int, int]]] = []
    build: PinnedClockBuild
    for build in test_case.builds:
        clock: datetime = datetime.fromisoformat(
            f"{day_zero + timedelta(days=build.day)}T{build.time}:00"
        )
        write_watermark_events(
            project_dir=project_dir,
            input_kind=input_kind,
            day_zero=day_zero,
            clock=clock,
            value=build.seed_value,
        )
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=build.command,
            project_dir=project_dir,
            env={"PYTHONPATH": str(plugin_dir), PINNED_CLOCK_ENV: f"{clock.isoformat()}+00:00"},
        )
        assert result.returncode == 0, build.description + result.stdout + result.stderr
        rows_after_each_build.append(watermark_day_rows(project_dir, day_zero))
    return tuple(rows_after_each_build)


def rolling_window_rows(project_dir: Path, today: date) -> dict[int, int]:
    """The rolling-window model's value per event day, keyed by days before today."""

    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=project_dir / "events.duckdb",
        sql="SELECT event_date, value FROM main.daily_events ORDER BY event_date",
    )
    return {(today - row[0]).days: row[1] for row in rows}


SNAPSHOT_VALIDITY_DATABASE: str = "validity_types.duckdb"


def load_raw_customers(db_path: Path, updated_at_type: str, rows: str) -> None:
    """Replace the source table with `rows`, typing updated_at as `updated_at_type`."""

    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(db_path))
    connection.execute(
        f"CREATE OR REPLACE TABLE main.raw_customers AS SELECT customer_id, plan, "
        f"CAST(updated_at AS {updated_at_type}) AS updated_at "
        f"FROM (VALUES {rows}) AS rows (customer_id, plan, updated_at)"
    )
    connection.close()


def warehouse_now(db_path: Path) -> Any:
    """The warehouse's current time as a snapshot stamps a TIMESTAMP validity column with it."""

    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(db_path))
    try:
        return connection.execute("SELECT CAST(CURRENT_TIMESTAMP AS TIMESTAMP)").fetchall()[0][0]
    finally:
        connection.close()


def snapshot_validity_project(tmp_path: Path, strategy_config: str) -> Path:
    """A project with one hard-delete-invalidating snapshot over raw_customers."""

    model: str = dedent(
        """
        MODEL (
          description "Customer plans over time",
          materialized snapshot,
          unique_key [customer_id],
          {strategy}
          invalidate_hard_deletes true
        );

        SELECT customer_id, plan, updated_at FROM __source("raw_customers")
        """
    ).format(strategy=strategy_config.replace("\n", "\n  "))
    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="validity_types",
        repo_files={
            "sqlbuild_project.toml": 'name = "validity_types"\nadapter = "duckdb"\n\n'
            f'[connection]\ndatabase = "{SNAPSHOT_VALIDITY_DATABASE}"\n',
            "sql/sources/raw.yml": (
                "sources:\n  - name: raw_customers\n    description: Customer plans.\n"
                "    schema: main\n    table: raw_customers\n"
            ),
            "sql/models/customer_plans.sql": model.strip() + "\n",
        },
    )


_BATCH_WINDOW_MODEL: str = dedent(
    """
    MODEL (
      description "Events by day in a rolling window",
      materialized incremental,
      incremental_strategy delete_insert,
      incremental_mode microbatch,
      microbatch_strategy rolling_window,
      cursor ts,
      cursor_type timestamp,
      cursor_grain day,
      lookback 2d,
      batch_size 1d,
      cursor_start "{start}",
      cursor_inputs (
        events ts,
      ),
    );

    SELECT {output_ts} AS ts, {output_value} AS value
    FROM __seed("events")
    WHERE ts >= __cursor_start() AND ts < __cursor_end()
    """
).strip()


def prepare_batch_window_project(
    *, tmp_path: Path, today: date, output_ts: str, ts_type: str = "TIMESTAMP"
) -> Path:
    """A rolling-window model from four days ago over `ts_type` events, cursor `output_ts`."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="batch_window",
        repo_files={
            "sqlbuild_project.toml": 'name = "batch_window"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "events.duckdb"\n',
            "sql/seeds/seeds.yml": (
                "seeds:\n- name: events\n  description: Events.\n  columns:\n"
                f"  - name: ts\n    type: {ts_type}\n  - name: value\n    type: INTEGER\n"
            ),
            "sql/models/daily_events.sql": _batch_window_model(
                today=today, output_ts=output_ts, output_value="value"
            ),
        },
    )


def write_batch_window_model(*, project_dir: Path, today: date, output_value: str) -> None:
    """Rewrite the model so it writes `output_value` as its value and its input's ts unchanged."""

    (project_dir / "sql/models/daily_events.sql").write_text(
        _batch_window_model(today=today, output_ts="ts", output_value=output_value)
    )


def _batch_window_model(*, today: date, output_ts: str, output_value: str) -> str:
    return (
        _BATCH_WINDOW_MODEL.format(
            start=today - timedelta(days=4), output_ts=output_ts, output_value=output_value
        )
        + "\n"
    )


def write_batch_window_events(*, project_dir: Path, today: date, events: int) -> None:
    """Seed `events` events at noon, one a day from four days ago, valued 1, 2, 3 and so on."""

    rows: str = "".join(
        f"{today - timedelta(days=4 - index)} 12:00:00,{index + 1}\n" for index in range(events)
    )
    (project_dir / "sql/seeds/events.csv").write_text("ts,value\n" + rows)


def write_batch_window_edge_events(*, project_dir: Path, today: date) -> None:
    """Seed two events in UTC, at the first and the last second of a day each, valued 1 and 2."""

    (project_dir / "sql/seeds/events.csv").write_text(
        "ts,value\n"
        f"{today - timedelta(days=3)} 00:00:00+00,1\n"
        f"{today - timedelta(days=2)} 23:59:59+00,2\n"
    )


def batch_window_values(*, project_dir: Path) -> tuple[int, ...] | None:
    """The model's values in cursor order, or None when its table does not exist."""

    db_path: Path = project_dir / "events.duckdb"
    tables: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql="SELECT 1 FROM information_schema.tables "
        "WHERE table_schema = 'main' AND table_name = 'daily_events'",
    )
    return _BATCH_WINDOW_READERS[bool(tables)](db_path)


def _batch_window_rows(db_path: Path) -> tuple[int, ...]:
    return tuple(
        row[0]
        for row in query_duckdb(
            db_path=db_path, sql="SELECT value FROM main.daily_events ORDER BY ts, value"
        )
    )


_BATCH_WINDOW_READERS: dict[bool, Callable[[Path], tuple[int, ...] | None]] = {
    False: lambda _db_path: None,
    True: _batch_window_rows,
}


_DELIVERY_WINDOW_ROWS: tuple[str, ...] = (
    "1,2026-02-25,2026-02-25",
    "2,2026-02-26,2026-02-26",
    "3,2026-02-27,2026-03-04",
    "4,2026-02-27,2026-02-27",
    "5,2026-02-28,2026-02-28",
)


def prepare_delivery_window_project(
    *,
    tmp_path: Path,
    strategy: str = "delete_insert",
    cursor: str = "delivered_on",
    promotion_mode: str = "staged",
) -> Path:
    """A cursor incremental model read by order day, by default delete_insert by delivery day."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="delivery_window",
        repo_files={
            "sqlbuild_project.toml": 'name = "delivery_window"\nadapter = "duckdb"\n\n'
            '[connection]\ndatabase = "deliveries.duckdb"\n\n'
            f'[settings]\ntable_promotion_mode = "{promotion_mode}"\n',
            "sql/seeds/seeds.yml": (
                "seeds:\n- name: deliveries\n  description: Deliveries.\n  columns:\n"
                "  - name: delivery_id\n    type: INTEGER\n  - name: ordered_on\n    type: DATE\n"
                "  - name: delivered_on\n    type: DATE\n"
            ),
            "sql/models/delivery_events.sql": dedent(
                """
                MODEL (
                  description "Deliveries by delivery day, read by order day",
                  materialized incremental,
                  incremental_strategy {strategy},
                  cursor {cursor},
                  cursor_type timestamp,
                  cursor_grain day,
                  cursor_inputs (
                    deliveries ordered_on,
                  ),
                );

                SELECT delivery_id, ordered_on, delivered_on
                FROM __seed("deliveries")
                WHERE ordered_on >= __cursor_start() AND ordered_on < __cursor_end()
                """
            )
            .lstrip()
            .replace("{strategy}", strategy)
            .replace("{cursor}", cursor),
        },
    )


def write_delivery_window_rows(*, project_dir: Path, deliveries: int) -> None:
    """Seed the first `deliveries` deliveries; the third is delivered days after its order day."""

    (project_dir / "sql/seeds/deliveries.csv").write_text(
        "delivery_id,ordered_on,delivered_on\n"
        + "".join(f"{row}\n" for row in _DELIVERY_WINDOW_ROWS[:deliveries])
    )


def delivery_window_ids(*, project_dir: Path) -> tuple[int, ...] | None:
    """The model's delivery ids, in order, or None when its table does not exist."""

    db_path: Path = project_dir / "deliveries.duckdb"
    tables: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql="SELECT 1 FROM information_schema.tables "
        "WHERE table_schema = 'main' AND table_name = 'delivery_events'",
    )
    return _DELIVERY_WINDOW_READERS[bool(tables)](db_path)


def _delivery_window_rows(db_path: Path) -> tuple[int, ...]:
    return tuple(
        row[0]
        for row in query_duckdb(
            db_path=db_path, sql="SELECT delivery_id FROM main.delivery_events ORDER BY 1"
        )
    )


_DELIVERY_WINDOW_READERS: dict[bool, Callable[[Path], tuple[int, ...] | None]] = {
    False: lambda _db_path: None,
    True: _delivery_window_rows,
}


def prepare_preserve_own_tables_project(
    *, tmp_path: Path, target_lines: str, adapter_source: str
) -> Path:
    """An inline DuckDB project built with a cost-recording adapter and a `preserve` target."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="preserve_own_tables",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "preserve_own_tables"\nadapter = "duckdb_costs"\n'
                'default_target = "live"\n\n'
                '[connection]\ndatabase = "warehouse.duckdb"\n\n'
                f"[targets.live]\n{target_lines}\n"
                '[defaults]\nmaterialized = "table"\nschema = "marts"\n\n'
                "[rules]\nselect = []\n"
            ),
            "sql/models/orders.sql": (
                'MODEL (description "Orders.");\n\n'
                "SELECT 1 AS order_id, 100 AS amount_cents\n"
                "UNION ALL\nSELECT 2 AS order_id, 200 AS amount_cents\n"
            ),
            "python/adapters/duckdb_costs.py": adapter_source,
        },
    )


NO_DEFAULT_SCHEMA_ADAPTER: str = (
    "from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter\n\n\n"
    "class DuckDbNoDefaultSchemaAdapter(DuckDbAdapter):\n"
    '    adapter_name = "duckdb_costs"\n\n'
    "    def default_schema(self):\n"
    "        return None\n"
)
_AUDITED_ORDERS: str = (
    'MODEL (description "Orders.",\n  columns (order_id (audits [not_null])),\n);\n\n'
    "SELECT 1 AS order_id, 100 AS amount_cents\n"
)
_REGIONS_SEED: dict[str, str] = {
    "sql/seeds/regions.csv": "region_id\n1\n",
    "sql/seeds/schema.yml": (
        "seeds:\n  - name: regions\n    description: Regions.\n"
        "    columns:\n      - name: region_id\n        type: INTEGER\n"
    ),
}


def prepare_unplaced_own_tables_project(*, tmp_path: Path) -> Path:
    """A `preserve` project on an adapter without a default schema, with an audit and a seed."""

    project_dir: Path = prepare_preserve_own_tables_project(
        tmp_path=tmp_path,
        target_lines='schema = "preserve"\n',
        adapter_source=NO_DEFAULT_SCHEMA_ADAPTER,
    )
    _ = (project_dir / "sql/models/orders.sql").write_text(_AUDITED_ORDERS, encoding="utf-8")
    (project_dir / "sql/seeds").mkdir(parents=True, exist_ok=True)
    for relative, content in _REGIONS_SEED.items():
        _ = (project_dir / relative).write_text(content, encoding="utf-8")
    return project_dir


def duckdb_schema_names(db_path: Path) -> set[str]:
    """The schemas in a DuckDB file."""

    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path, sql="SELECT schema_name FROM information_schema.schemata"
    )
    return {str(row[0]) for row in rows}


def duckdb_table_schemas(db_path: Path, name: str) -> set[str]:
    """The schemas holding a table called `name` in a DuckDB file."""

    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql=f"SELECT table_schema FROM information_schema.tables WHERE table_name = '{name}'",
    )
    return {str(row[0]) for row in rows}


def write_raw_customer(*, db_path: Path, plan: str, updated_at: str) -> None:
    """Replace `main.raw_customers` with customer 1 on `plan`, updated at `updated_at`."""

    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(db_path))
    connection.execute(
        "CREATE OR REPLACE TABLE main.raw_customers AS "
        f"SELECT 1 AS customer_id, '{plan}' AS plan, TIMESTAMP '{updated_at}' AS updated_at"
    )
    connection.close()


def duckdb_relations(db_path: Path) -> set[tuple[str, str]]:
    """Every `(schema, name)` table and view in a DuckDB file."""

    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path, sql="SELECT table_schema, table_name FROM information_schema.tables"
    )
    return {(str(row[0]), str(row[1])) for row in rows}


def recalled_statement_text(*, project_dir: Path) -> str:
    """The SQL of every statement the project's recalled invocations ran, one per line."""

    with sqlite3.connect(project_dir / "logs" / "recall.sqlite3") as store:
        rows: list[tuple[str]] = store.execute(
            "SELECT a.content FROM statements AS s "
            "JOIN artifacts AS a ON a.statement_id = s.statement_id"
        ).fetchall()
    return "\n".join(str(content) for (content,) in rows)


def recalled_skip_causes(*, project_dir: Path) -> dict[str, tuple[object, object]]:
    """Each recalled skipped node's `because_of` and `root`, by resource id."""

    with sqlite3.connect(project_dir / "logs" / "recall.sqlite3") as store:
        rows: list[tuple[str, str]] = store.execute(
            "SELECT resource_id, payload FROM recall_events "
            "WHERE event_type = 'resource_attempt_skipped'"
        ).fetchall()
    causes: dict[str, tuple[object, object]] = {}
    for resource_id, payload in rows:
        fields: dict[str, object] = json.loads(payload)
        causes[resource_id] = (fields.get("because_of"), fields.get("root"))
    return causes


def recalled_listing_schemas(*, project_dir: Path) -> set[str]:
    """The schemas named in the schema filters of the project's recalled relation listings."""

    filters: list[str] = re.findall(
        r"table_schema IN \(([^)]*)\)", recalled_statement_text(project_dir=project_dir)
    )
    return set(re.findall(r"'([^']*)'", ",".join(filters)))


FAILED_UPSTREAM_DATABASE: str = "shop.duckdb"
_FAILED_UPSTREAM_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/loaders/failed_upstream"
)
# Each shape's fixture folders and project settings: the round trip adds an asset reading SQL.
_FAILED_UPSTREAM_SHAPES: dict[bool, tuple[tuple[str, ...], str]] = {
    False: (("project",), ""),
    True: (("project", "round_trip"), "\n[settings]\nallow_warehouse_round_trips = true\n"),
}


class FailedUpstreamBuild(NamedTuple):
    """A build of DuckShop's failed-upstream case: its result, the nodes that ran, its project."""

    result: subprocess.CompletedProcess[str]
    calls: tuple[str, ...]
    project_dir: Path


def _fixture_files(root: Path) -> dict[str, str]:
    return {
        path.relative_to(root).as_posix(): path.read_text(encoding="utf-8")
        for path in sorted(filter(Path.is_file, root.rglob("*")))
    }


def failed_upstream_project_files(
    *, round_trip: bool, extra_trees: tuple[str, ...] = ()
) -> dict[str, str]:
    """DuckShop's failed-upstream case, round-trip when `round_trip` is set, plus `extra_trees`."""

    trees, settings = _FAILED_UPSTREAM_SHAPES[round_trip]
    files: dict[str, str] = {}
    for tree in (*trees, *extra_trees):
        files.update(_fixture_files(_FAILED_UPSTREAM_FIXTURE / tree))
    files["sqlbuild_project.toml"] = (
        'name = "failed_upstream"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
        f'[connection]\ndatabase = "{FAILED_UPSTREAM_DATABASE}"\n\n'
        f'[targets.dev]\nschema = "main"\n{settings}'
    )
    return files


def asset_case_files(case: str) -> dict[str, str]:
    """DuckShop's failed-upstream asset case `case`, such as `join` or `read_side`, as a project."""

    files: dict[str, str] = _fixture_files(_FAILED_UPSTREAM_FIXTURE / case)
    files["sqlbuild_project.toml"] = (
        'name = "failed_upstream"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
        f'[connection]\ndatabase = "{FAILED_UPSTREAM_DATABASE}"\n\n'
        '[targets.dev]\nschema = "main"\n'
    )
    return files


def every_kind_project_files(*, landing: Path) -> dict[str, str]:
    """DuckShop's node of every kind downstream of a failure, its files load reading `landing`."""

    files: dict[str, str] = _fixture_files(_FAILED_UPSTREAM_FIXTURE / "every_kind")
    files["sqlbuild_project.toml"] = (
        'name = "every_kind"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
        f'[connections.local]\ndatabase = "{FAILED_UPSTREAM_DATABASE}"\n\n'
        f'[connections.landing]\nkind = "filesystem"\nroot = "{landing.as_posix()}"\n\n'
        '[targets.dev]\nconnection = "local"\nschema = "dev"\nloader_schema = "raw"\n'
    )
    return files


def listed_failed_upstream_selection(source: str) -> tuple[str, ...]:
    """Every node named, as a job's frozen selection is, with the loader's source named `source`."""

    return ("-s", "fetch_orders", "clean_orders", "stage_orders", source, "orders_from_bucket")


def run_failed_upstream_build(
    *,
    tmp_path: Path,
    files: dict[str, str],
    command: tuple[str, ...],
    env: tuple[tuple[str, str], ...],
) -> FailedUpstreamBuild:
    """Build `files` with `command`, each Python node noting its name in a calls file as it runs."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="failed_upstream", repo_files=files
    )
    calls_file: Path = tmp_path / "calls.txt"
    calls_file.touch()
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=command, project_dir=project_dir, env={"CALLS_FILE": str(calls_file), **dict(env)}
    )
    calls: tuple[str, ...] = tuple(calls_file.read_text(encoding="utf-8").split())
    return FailedUpstreamBuild(result=result, calls=calls, project_dir=project_dir)


def run_read_side_build(*, tmp_path: Path, command: tuple[str, ...]) -> FailedUpstreamBuild:
    """Build DuckShop's `read_side` case with `command`, its snapshot set to fail."""

    return run_failed_upstream_build(
        tmp_path=tmp_path,
        files=asset_case_files("read_side"),
        command=command,
        env=(("FAIL_SNAPSHOT", "1"),),
    )


def declared_order_project(
    *,
    tmp_path: Path,
    materialization: str,
    model_sql: str,
    extra_source_columns: str = "",
    declared_columns: str = "",
    source_columns: str = DECLARED_ORDER_SOURCE_COLUMNS,
) -> Path:
    """A DuckDB project with one contracted `orders` model, declared out of selected order."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="declared_order",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "declared_order"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "warehouse.duckdb"\n'
            ),
            "sql/sources/raw.yml": (
                "sources:\n  - name: raw_orders\n    description: Test source raw_orders.\n"
                "    schema: main\n    table: raw_orders\n" + source_columns
            ),
            "sql/models/orders.sql": declared_order_model(
                materialization=materialization,
                columns=declared_columns or DECLARED_ORDER_COLUMNS,
                model_sql=model_sql,
            ),
        },
    )
    execute_duckdb(
        db_path=project_dir / "warehouse.duckdb",
        sql=DECLARED_ORDER_SOURCE_SQL + extra_source_columns,
    )
    return project_dir


def declared_order_model(*, materialization: str, columns: str, model_sql: str) -> str:
    """The `orders` model file with an enforced contract declaring `columns`."""

    return (
        "MODEL (description 'Test model orders.',\n"
        f"  materialized {materialization},\n"
        "  contract enforced,\n"
        f"  columns ({columns}),\n"
        ");\n\n"
        f"{model_sql}"
    )


def built_table_columns(*, project_dir: Path) -> tuple[str, ...]:
    """The built `orders` table's columns in ordinal order."""

    return tuple(
        str(row[0])
        for row in query_duckdb(
            db_path=project_dir / "warehouse.duckdb",
            sql=(
                "SELECT column_name FROM information_schema.columns "
                "WHERE table_name = 'orders' ORDER BY ordinal_position"
            ),
        )
    )


DECLARED_KEYS_PROJECT_TOML: str = (
    dedent(
        """
        name = "declared_keys_project"
        adapter = "duckdb"

        [connection]
        database = "declared_keys.duckdb"

        [rules]
        select = []
        """
    ).strip()
    + "\n"
)
CLEAN_ORDER_KEY_CUSTOMERS: str = "('eu', 1), ('eu', 2), ('us', 1)"
CLEAN_ORDER_KEY_ORDERS: str = "(1, 'eu', 1), (2, NULL, 9), (3, 'us', 1)"


def declared_keys_project(tmp_path: Path, customer_rows: str, order_rows: str) -> Path:
    """Write a customers/orders project whose models declare a composite PK and FK."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="declared_keys_project",
        repo_files={
            "sqlbuild_project.toml": DECLARED_KEYS_PROJECT_TOML,
            "sql/models/customers.sql": dedent(
                f"""
                MODEL (description "Customers per region.",
                  materialized table,
                  columns (
                    region (type VARCHAR),
                    customer_id (type INTEGER),
                  ),
                  keys (primary [region, customer_id]),
                );

                SELECT * FROM (VALUES {customer_rows}) AS t(region, customer_id)
                """
            ).strip()
            + "\n",
            "sql/models/orders.sql": dedent(
                f"""
                MODEL (description "Orders with their customer.",
                  materialized table,
                  columns (
                    order_id (type INTEGER, key primary, audits [unique (severity warn)]),
                    region (type VARCHAR),
                    customer_id (type INTEGER),
                  ),
                  keys (foreign [
                    (
                      columns [region, customer_id],
                      to __ref("customers"),
                      fields [region, customer_id],
                    ),
                  ]),
                );

                SELECT * FROM (VALUES {order_rows}) AS t(order_id, region, customer_id)
                """
            ).strip()
            + "\n",
        },
    )


_FAN_OUT_TIMELINE: str = (
    "import threading\nimport time\nfrom pathlib import Path\n\n"
    "_lock = threading.Lock()\n\n\n"
    "def mark(name: str, event: str) -> None:\n"
    "    with _lock, (Path(__file__).parents[2] / 'timeline.txt').open('a') as timeline:\n"
    "        timeline.write(f'{name} {event} {time.monotonic()}\\n')\n"
)


def _fan_out_export(name: str, *, reads_model: bool) -> str:
    """An export that marks its start and end, sleeps, logs once and runs one statement."""

    return (
        "import time\n"
        "from python.nodes.timeline import mark\n"
        + {
            True: "from sqlbuild.refs import model\n",
            False: "from python.nodes.orders.asset import load_orders\n",
        }[reads_model]
        + "from sqlbuild.assets import asset\n\n\n"
        + {
            True: '@asset(depends_on=model("orders"))\n',
            False: "@asset(depends_on=[load_orders])\n",
        }[reads_model]
        + f"def {name}(ctx):\n"
        f'    """Export orders as {name}."""\n'
        f'    mark("{name}", "start")\n'
        f"    time.sleep({FAN_OUT_SLEEP_SECONDS})\n"
        f'    ctx.log.info("exporting {name}")\n'
        f"    ctx.query(\"SELECT '{name}' AS exporter\")\n"
        f'    mark("{name}", "end")\n'
    )


def _fan_out_files(*, reads_model: bool) -> dict[str, str]:
    """A root, a SQL model or a Python asset, feeding the exports, and a follow-up of the first."""

    root: dict[str, str] = {
        True: {
            "sql/models/orders.sql": (
                "MODEL (description 'The orders every export reads.', materialized table);\n"
                "SELECT 1 AS order_id\n"
            )
        },
        False: {
            "python/nodes/orders/asset.py": (
                "from python.nodes.timeline import mark\n"
                "from sqlbuild.assets import asset\n\n\n"
                "@asset()\n"
                "def load_orders(ctx):\n"
                '    """Load the orders every export reads."""\n'
                '    mark("orders", "start")\n'
                '    mark("orders", "end")\n'
            )
        },
    }[reads_model]
    return {
        "sqlbuild_project.toml": (
            'name = "shop"\nadapter = "duckdb"\n\n[connection]\ndatabase = "shop.duckdb"\n\n'
            '[targets.dev]\nschema = "main"\n'
        ),
        "python/nodes/timeline.py": _FAN_OUT_TIMELINE,
        **root,
        **{
            f"python/nodes/exports/{name}/asset.py": _fan_out_export(name, reads_model=reads_model)
            for name in FAN_OUT_EXPORTS
        },
        "python/nodes/exports/notify/asset.py": (
            "from python.nodes.exports.export_1.asset import export_1\n"
            "from python.nodes.timeline import mark\n"
            "from sqlbuild.assets import asset\n\n\n"
            "@asset(depends_on=[export_1])\n"
            "def notify_export_1(ctx):\n"
            '    """Tell the shop the first export finished."""\n'
            '    mark("notify_export_1", "start")\n'
            '    mark("notify_export_1", "end")\n'
        ),
    }


def _fan_out_intervals(timeline: str) -> dict[str, tuple[float, float]]:
    """Each node's start and end, from the lines its function wrote."""

    marks: dict[tuple[str, str], float] = {}
    for line in timeline.splitlines():
        name, event, at = line.split()
        marks[(name, event)] = float(at)
    names: set[str] = {name for name, _ in marks}
    return {name: (marks[(name, "start")], marks[(name, "end")]) for name in names}


def _most_at_once(intervals: dict[str, tuple[float, float]]) -> int:
    """The most nodes running at one moment; one that ends as another starts does not overlap."""

    events: list[tuple[float, int]] = sorted(
        [(start, 1) for start, _ in intervals.values()]
        + [(end, -1) for _, end in intervals.values()]
    )
    running: int = 0
    most: int = 0
    for _, change in events:
        running += change
        most = max(most, running)
    return most


def _recalled_exporters(project_dir: Path) -> list[tuple[str, str]]:
    """Each recalled export statement's node, with the export its SQL names."""

    with sqlite3.connect(project_dir / "logs" / "recall.sqlite3") as store:
        rows: list[tuple[str, bytes]] = store.execute(
            "SELECT s.resource_id, a.content FROM statements AS s "
            "JOIN artifacts AS a ON a.statement_id = s.statement_id "
            "WHERE a.content LIKE '%AS exporter'"
        ).fetchall()
    exporters: list[tuple[str, str]] = []
    for resource_id, content in rows:
        named: re.Match[str] | None = re.search(r"'(\w+)' AS exporter", bytes(content).decode())
        assert named is not None, content
        exporters.append((resource_id, f"asset:{named.group(1)}"))
    return sorted(exporters)


def run_fan_out(*, tmp_path: Path, concurrency: int, reads_model: bool) -> PythonFanOutBuild:
    """Build a root feeding the sleeping exports at `concurrency` and measure how they ran."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="shop", repo_files=_fan_out_files(reads_model=reads_model)
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--concurrency", str(concurrency)),
        project_dir=project_dir,
    )
    output: str = result.stdout + result.stderr
    intervals: dict[str, tuple[float, float]] = _fan_out_intervals(
        (project_dir / "timeline.txt").read_text()
    )
    exports: list[tuple[float, float]] = [intervals[name] for name in FAN_OUT_EXPORTS]
    upstream_of: dict[str, str] = {
        "notify_export_1": "export_1",
        **{True: {}, False: dict.fromkeys(FAN_OUT_EXPORTS, "orders")}[reads_model],
    }
    return PythonFanOutBuild(
        returncode=result.returncode,
        output=output,
        most_at_once=_most_at_once(intervals),
        fan_out_seconds=max(end for _, end in exports) - min(start for start, _ in exports),
        upstream_gaps={
            name: intervals[name][0] - intervals[upstream][1]
            for name, upstream in upstream_of.items()
        },
        logged_exporters=sorted(re.findall(r"asset\s+(\S+)\s+log\s+exporting (\S+)", output)),
        recalled_exporters=_recalled_exporters(project_dir),
    )


def _item_fan_out_files(*, reads_model: bool) -> dict[str, str]:
    """One asset whose discover set has `ITEM_FAN_OUT_ITEMS` sleeping items, all allowed at once."""

    return {
        "sqlbuild_project.toml": (
            'name = "shop"\nadapter = "duckdb"\n\n[connection]\ndatabase = "shop.duckdb"\n\n'
            '[targets.dev]\nschema = "main"\n'
        ),
        "python/nodes/timeline.py": _FAN_OUT_TIMELINE,
        **{
            True: {
                "sql/models/orders.sql": (
                    "MODEL (description 'The orders every batch reads.', materialized table);\n"
                    "SELECT 1 AS order_id\n"
                )
            },
            False: {},
        }[reads_model],
        "python/nodes/batches/asset.py": (
            "import time\n"
            "from python.nodes.timeline import mark\n"
            "from sqlbuild.assets import AssetContext, asset\n"
            "from sqlbuild.discovery import Discovered, Item, discover\n"
            "from sqlbuild.refs import model\n\n\n"
            "@discover\n"
            "def batches() -> Discovered:\n"
            '    """Independent order batches."""\n'
            "    return Discovered(\n"
            "        items=[\n"
            '            Item(id=f"batch_{i}", args={"batch": f"batch_{i}"})\n'
            f"            for i in range({ITEM_FAN_OUT_ITEMS})\n"
            "        ],\n"
            f"        max_parallel={ITEM_FAN_OUT_ITEMS},\n"
            "    )\n\n\n"
            + {
                True: '@asset(for_each=batches, depends_on=model("orders"))\n',
                False: "@asset(for_each=batches)\n",
            }[reads_model]
            + "def export_batch(ctx: AssetContext, batch: str) -> None:\n"
            '    """Export one batch."""\n'
            '    mark(batch, "start")\n'
            f"    time.sleep({FAN_OUT_SLEEP_SECONDS})\n"
            '    mark(batch, "end")\n'
        ),
    }


def run_item_fan_out(
    *, tmp_path: Path, concurrency: int, reads_model: bool
) -> PythonItemFanOutBuild:
    """Build the asset's discovered items at `concurrency` and measure how many ran at once."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files=_item_fan_out_files(reads_model=reads_model),
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--discover", "--concurrency", str(concurrency)),
        project_dir=project_dir,
    )
    intervals: dict[str, tuple[float, float]] = _fan_out_intervals(
        (project_dir / "timeline.txt").read_text()
    )
    return PythonItemFanOutBuild(
        returncode=result.returncode,
        output=result.stdout + result.stderr,
        items_run=len(intervals),
        most_at_once=_most_at_once(intervals),
    )


def _source_load_export(index: int, *, seconds: float, reads_model: bool) -> str:
    """An export that marks its start and end around a sleep of `seconds`."""

    return (
        "import time\n"
        "from python.nodes.timeline import mark\n"
        "from sqlbuild.assets import asset\n"
        "from sqlbuild.refs import model\n\n\n"
        + {True: '@asset(depends_on=model("base_orders"))\n', False: "@asset()\n"}[reads_model]
        + f"def export_{index}(ctx):\n"
        f'    """Upload order file {index}."""\n'
        f'    mark("export_{index}", "start")\n'
        f"    time.sleep({seconds})\n"
        f'    mark("export_{index}", "end")\n'
    )


def _source_load_loader(index: int) -> str:
    """A loader of source `orders_<index>`, after export `index`, that marks its start."""

    return (
        "import time\n"
        f"from python.nodes.exports.export_{index}.asset import export_{index}\n"
        "from python.nodes.timeline import mark\n"
        "from sqlbuild.loaders import loader\n\n\n"
        f'@loader(write_strategy="replace", depends_on=[export_{index}])\n'
        f"def orders_{index}(ctx):\n"
        f'    """Orders from file {index}."""\n'
        f'    mark("orders_{index}", "start")\n'
        f"    time.sleep({SOURCE_LOAD_SLOW_SECONDS / 4})\n"
        f'    mark("orders_{index}", "end")\n'
        f'    return [{{"order_id": {index}}}]\n'
    )


def run_source_load_start(
    *, tmp_path: Path, reads_model: bool, concurrency: int
) -> SourceLoadStartBuild:
    """Build three exports, the second slow, each feeding a source, and time the loads."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "shop"\nadapter = "duckdb"\n\n[connection]\ndatabase = "shop.duckdb"\n\n'
                '[targets.dev]\nschema = "main"\n\n'
                f"[settings]\nallow_warehouse_round_trips = {str(reads_model).lower()}\n"
            ),
            "python/nodes/timeline.py": _FAN_OUT_TIMELINE,
            "python/nodes/exports/export_1/asset.py": _source_load_export(
                1, seconds=0, reads_model=reads_model
            ),
            "python/nodes/exports/export_2/asset.py": _source_load_export(
                2, seconds=SOURCE_LOAD_SLOW_SECONDS, reads_model=reads_model
            ),
            # A short third export and its load: with loaders on a budget of their own, the
            # first load would run beside both other exports.
            "python/nodes/exports/export_3/asset.py": _source_load_export(
                3, seconds=SOURCE_LOAD_SLOW_SECONDS / 4, reads_model=reads_model
            ),
            "python/nodes/loaders/orders_3/loader.py": _source_load_loader(3),
            "python/nodes/loaders/orders_1/loader.py": _source_load_loader(1),
            "python/nodes/loaders/orders_2/loader.py": _source_load_loader(2),
            "sql/sources/orders.yml": (
                "sources:\n"
                "  - name: orders_1\n    description: Orders from file 1.\n    managed: true\n"
                "  - name: orders_2\n    description: Orders from file 2.\n    managed: true\n"
                "  - name: orders_3\n    description: Orders from file 3.\n    managed: true\n"
            ),
            "sql/models/base_orders.sql": (
                "MODEL (description 'Orders the exports read.', materialized table);\n"
                "SELECT 1 AS order_id\n"
            ),
            "sql/models/all_orders.sql": (
                "MODEL (description 'Orders from every file.', materialized table);\n"
                'SELECT order_id FROM __source("orders_1")\n'
                'UNION ALL SELECT order_id FROM __source("orders_2")\n'
                'UNION ALL SELECT order_id FROM __source("orders_3")\n'
            ),
        },
    )
    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build", "--concurrency", str(concurrency)), project_dir=project_dir
    )
    timeline: str = (project_dir / "timeline.txt").read_text()
    marks: dict[tuple[str, str], float] = {}
    for line in timeline.splitlines():
        name, event, at = line.split()
        marks[(name, event)] = float(at)
    return SourceLoadStartBuild(
        returncode=result.returncode,
        output=result.stdout + result.stderr,
        marks=marks,
        first_load_waited_for_its_export=marks[("orders_1", "start")] >= marks[("export_1", "end")],
        first_load_before_slow_export_ended=marks[("orders_1", "start")]
        < marks[("export_2", "end")],
        second_load_waited_for_its_export=marks[("orders_2", "start")]
        >= marks[("export_2", "end")],
        most_at_once=_most_at_once(_fan_out_intervals(timeline)),
    )


_COMMENTS_PROJECT_TOML: str = dedent(
    """
    name = "comments_project"
    adapter = "duckdb"

    [connection]
    database = "warehouse.duckdb"
    """
).strip()
_COMMENTS_SEED_YAML: str = (
    "seeds:\n"
    "  - name: orders_raw\n"
    "    description: Raw orders.\n"
    "    columns:\n"
    "      - name: id\n"
    "        type: INTEGER\n"
    "        description: Order id.\n"
    "      - name: amount\n"
    "        type: INTEGER\n"
)


def commented_incremental_sql(description: str, id_column: str) -> str:
    """An incremental model over the `orders_raw` seed, declaring `id_column` before `amount`."""

    return (
        dedent(
            f"""
        MODEL (description "{description}",
          materialized incremental,
          incremental_strategy append,
          cursor id,
          cursor_type integer,
          cursor_inputs (
            orders_raw id,
          ),
          columns (
            {id_column}
            amount (description "Amount in cents."),
          ),
        );

        SELECT id, amount FROM __seed("orders_raw")
        """
        ).strip()
        + "\n"
    )


def comments_project(
    tmp_path: Path, settings: str, project_toml: str = _COMMENTS_PROJECT_TOML
) -> Path:
    """A project, on DuckDB by default, with a described seed, view, table and incremental model."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="comments_project",
        repo_files={
            "sqlbuild_project.toml": f"{project_toml}\n{settings}",
            "sql/seeds/schema.yml": _COMMENTS_SEED_YAML,
            "sql/seeds/orders_raw.csv": "id,amount\n1,10\n2,20\n",
            "sql/models/orders_view.sql": (
                'MODEL (description "Orders as a view.", materialized view,'
                ' columns (id (description "View id.")));\n\n'
                'SELECT id FROM __seed("orders_raw")\n'
            ),
            "sql/models/orders_table.sql": (
                'MODEL (description "Orders as a table.", materialized table);\n\n'
                'SELECT id, amount FROM __seed("orders_raw")\n'
            ),
            "sql/models/orders_incremental.sql": commented_incremental_sql(
                "Orders kept incrementally.", 'id (description "Incremental id."),'
            ),
        },
    )


def described_templates_project(
    tmp_path: Path,
    descriptions: tuple[str, str, str],
    project_settings: str = "",
    select_list: str = "id, amount",
) -> Path:
    """A DuckDB project with var `currency` and `project_settings`, a table `orders` selecting
    `select_list` from the seed with the MODEL settings `model_settings` (such as its description)
    ahead of its own, a described column `id`, and a described source `raw_orders`."""

    model_settings, column_description, source_description = descriptions

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="comments_project",
        repo_files={
            "sqlbuild_project.toml": (
                f'{_COMMENTS_PROJECT_TOML}\n\n[vars]\ncurrency = "EUR"\n{project_settings}'
            ),
            "sql/seeds/schema.yml": _COMMENTS_SEED_YAML,
            "sql/seeds/orders_raw.csv": "id,amount\n1,10\n2,20\n",
            "sql/sources/raw.yml": (
                "sources:\n  - name: raw_orders\n"
                f"    description: '{source_description}'\n"
                "    schema: main\n    table: orders_raw\n"
            ),
            "sql/models/orders.sql": (
                f"MODEL ({model_settings}materialized table,"
                f' columns (id (description "{column_description}")));\n\n'
                f'SELECT {select_list} FROM __seed("orders_raw")\n'
            ),
        },
    )


def undescribed_model_project(tmp_path: Path, settings: str, extra_files: dict[str, str]) -> Path:
    """A DuckDB project with a described table `named`, an undescribed table `bare` and
    `extra_files`."""

    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="comments_project",
        repo_files={
            **extra_files,
            "sqlbuild_project.toml": f"{_COMMENTS_PROJECT_TOML}\n{settings}",
            "sql/models/named.sql": (
                'MODEL (description "Named.", materialized table);\n\nSELECT 1 AS id\n'
            ),
            "sql/models/bare.sql": "MODEL (materialized table);\n\nSELECT 2 AS id\n",
        },
    )


def duckdb_relation_comments(project_dir: Path) -> dict[str, object]:
    """Each commented relation and `relation.column` in `main`, with its comment."""

    connection: duckdb.DuckDBPyConnection = duckdb.connect(
        str(project_dir / "warehouse.duckdb"), read_only=True
    )
    try:
        rows: list[tuple[str, str]] = connection.execute(
            "SELECT table_name, comment FROM duckdb_tables()"
            " WHERE schema_name = 'main' AND comment IS NOT NULL"
            " UNION ALL SELECT view_name, comment FROM duckdb_views()"
            " WHERE schema_name = 'main' AND NOT internal AND comment IS NOT NULL"
            " UNION ALL SELECT table_name || '.' || column_name, comment FROM duckdb_columns()"
            " WHERE schema_name = 'main' AND comment IS NOT NULL"
        ).fetchall()
    finally:
        connection.close()
    return dict(rows)


def build_succeeds(project_dir: Path) -> None:
    """Run `sqb build` and fail the test with its output unless it succeeds."""

    result: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert result.returncode == 0, result.stdout + result.stderr


def recorded_microbatch_generation(db_path: Path) -> str:
    """The one generation the microbatch ledger adopts, beside any full refresh's pending copy."""

    rows: list[tuple[Any, ...]] = query_duckdb(
        db_path=db_path,
        sql=(
            "SELECT DISTINCT physical_generation_id FROM main._sqlbuild_microbatches "
            "WHERE physical_generation_id NOT LIKE 'rebuild:%'"
        ),
    )
    assert len(rows) == 1, rows
    return str(rows[0][0])


def rewind_orders_to_marker_release(db_path: Path) -> str:
    """Leave `orders`' microbatch state as releases with a generation marker comment did.

    Drops the pending history those releases never wrote, moves every other ledger event to a
    fresh generation, puts that generation's marker in the table comment, and drops the comments
    hash from recorded fingerprints; returns the generation.
    """

    generation: str = uuid4().hex
    connection: duckdb.DuckDBPyConnection = duckdb.connect(str(db_path))
    try:
        connection.execute(
            "DELETE FROM main._sqlbuild_microbatches WHERE physical_generation_id LIKE 'rebuild:%'"
        )
        connection.execute(
            "UPDATE main._sqlbuild_microbatches SET physical_generation_id = ?", [generation]
        )
        connection.execute(f"COMMENT ON TABLE main.orders IS 'sqlbuild-generation:{generation}:'")
        event_id: str
        encoded: str
        for event_id, encoded in connection.execute(
            "SELECT event_id, metadata_json_b64 FROM main._sqlbuild_fingerprints"
        ).fetchall():
            metadata: dict[str, Any] = json.loads(base64.b64decode(encoded))
            metadata.pop("comments_hash", None)
            connection.execute(
                "UPDATE main._sqlbuild_fingerprints SET metadata_json_b64 = ? WHERE event_id = ?",
                [base64.b64encode(json.dumps(metadata).encode()).decode(), event_id],
            )
    finally:
        connection.close()
    return generation


CROSS_TABLE_AUDIT_DATABASE: str = "shop.duckdb"
_CROSS_TABLE_AUDIT_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/cross_table_audit_gates"
)


def prepare_cross_table_audit_project(
    *, tmp_path: Path, audit_severity: str, unknown_customer_id: int
) -> Path:
    """Write the DuckShop cross-table audit edge case with its audit's severity and bad order."""

    files: dict[str, str] = {
        str(path.relative_to(_CROSS_TABLE_AUDIT_FIXTURE)): path.read_text(encoding="utf-8")
        for path in sorted(_CROSS_TABLE_AUDIT_FIXTURE.glob("sql/**/*.sql"))
    }
    files["sql/models/orders.sql"] = files["sql/models/orders.sql"].replace(
        "99", str(unknown_customer_id)
    )
    audit: str = "sql/audits/singular/orders_have_customers.sql"
    files[audit] = files[audit].replace("severity error", f"severity {audit_severity}")
    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="cross_table_audit_gates",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "cross_table_audit_gates"\nadapter = "duckdb"\n\n'
                f'[connection]\ndatabase = "{CROSS_TABLE_AUDIT_DATABASE}"\n'
            ),
            **files,
        },
    )


ORDER_THROUGH_UNSELECTED_FIXTURE: Path = (
    REPO_ROOT / "benchmarks/duckshop/edge_cases/order_through_unselected"
)


def order_through_unselected_project(tmp_path: Path, middle_materialized: str) -> Path:
    """DuckShop's orders, a middle model of `middle_materialized`, and what reads through it."""

    models: dict[str, str] = {
        str(path.relative_to(ORDER_THROUGH_UNSELECTED_FIXTURE)): path.read_text(encoding="utf-8")
        for path in sorted(
            chain(
                ORDER_THROUGH_UNSELECTED_FIXTURE.rglob("*.sql"),
                ORDER_THROUGH_UNSELECTED_FIXTURE.rglob("*.py"),
            )
        )
    }
    models["sql/models/order_view.sql"] = models["sql/models/order_view.sql"].replace(
        "materialized view", f"materialized {middle_materialized}"
    )
    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="order_project",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "order_project"\nadapter = "duckdb"\n\n'
                '[connection]\ndatabase = "orders.duckdb"\n'
            ),
            **models,
        },
    )


def output_line(output: str, pattern: str) -> int:
    """The index of the first line of `output` matching `pattern`."""

    return [bool(re.search(pattern, line)) for line in output.splitlines()].index(True)


_DRIFT_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/source_column_drift"
_DRIFT_FILES: tuple[str, ...] = (
    "sql/sources/raw.yml",
    "sql/models/order_labels.sql",
    "sql/models/order_notes.sql",
    "sql/models/order_events.sql",
    "sql/models/order_rows.sql",
    "sql/models/order_row_labels.sql",
)
_DRIFT_DATABASE: str = "warehouse.duckdb"
_DRIFT_RAW_TABLES: str = (
    "CREATE SCHEMA raw; "
    "CREATE TABLE raw.edge_orders (order_id BIGINT, label VARCHAR); "
    "INSERT INTO raw.edge_orders VALUES (1, 'gift'); "
    "CREATE TABLE raw.edge_order_notes (order_id BIGINT, note VARCHAR); "
    "INSERT INTO raw.edge_order_notes VALUES (1, 'leave at door'); "
    "CREATE TABLE raw.edge_order_events (order_id BIGINT, channel VARCHAR); "
    "INSERT INTO raw.edge_order_events VALUES (1, 'web')"
)


def built_source_column_drift_project(*, tmp_path: Path, alter_sql: str) -> Path:
    """The source column drift edge case, built once, with `alter_sql` then run on its warehouse."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="source_column_drift",
        repo_files={
            "sqlbuild_project.toml": (
                'name = "source_column_drift"\nadapter = "duckdb"\n\n'
                f'[connection]\ndatabase = "{_DRIFT_DATABASE}"\n'
            ),
            **{
                relative: (_DRIFT_FIXTURE / relative).read_text(encoding="utf-8")
                for relative in _DRIFT_FILES
            },
        },
    )
    execute_duckdb(db_path=project_dir / _DRIFT_DATABASE, sql=_DRIFT_RAW_TABLES)
    first: subprocess.CompletedProcess[str] = run_sqb(
        command=("--no-color", "build"), project_dir=project_dir
    )
    assert first.returncode == 0, first.stdout + first.stderr
    execute_duckdb(db_path=project_dir / _DRIFT_DATABASE, sql=alter_sql)
    return project_dir


def prepare_repeated_keys_project(
    *, strategy: str, tmp_path: Path, settings: str = ""
) -> tuple[Path, Path]:
    """A DuckDB project over an empty `main.raw_orders`, with `settings` in its project file."""

    project_dir: Path = prepare_inline_project(
        tmp_path=tmp_path,
        project_name="repeated_keys",
        repo_files=repeated_key_project_files(
            strategy=strategy, project_toml=_REPEATED_KEYS_TOML + settings, source_schema="main"
        ),
    )
    db_path: Path = project_dir / "repeated_keys.duckdb"
    with duckdb.connect(str(db_path)) as connection:
        connection.execute(
            "CREATE TABLE main.raw_orders "
            "(id INTEGER, loaded_at INTEGER, updated_at INTEGER, amount INTEGER)"
        )
    return project_dir, db_path


def load_repeated_keys_rows(db_path: Path, rows: str) -> None:
    """Replace `main.raw_orders`' rows with the `VALUES` list `rows`."""

    with duckdb.connect(str(db_path)) as connection:
        connection.execute("DELETE FROM main.raw_orders")
        connection.execute(f"INSERT INTO main.raw_orders VALUES {rows}")


_RETRY_EDGE_CASES: Path = Path("benchmarks/duckshop/edge_cases/orchestration")


def _retry_project_toml(limits: str) -> str:
    """The retry-stop project's settings with the build's `limits`."""
    return (
        'name = "backoff_export"\nadapter = "duckdb"\ndefault_target = "dev"\n\n'
        '[targets.dev.connection]\ndatabase = "warehouse.duckdb"\n' + limits
    )


def asset_retry_project(limits: str) -> tuple[dict[str, str], tuple[str, ...], str]:
    """An asset that retries itself every 4 seconds, the build command and its call-count file."""
    return (
        {
            "sqlbuild_project.toml": _retry_project_toml(limits),
            "python/nodes/exports/backoff_stopped_export/asset.py": (
                _RETRY_EDGE_CASES / "backoff_stopped_export.py"
            ).read_text(),
        },
        ("build",),
        "calls",
    )


def check_retry_project(limits: str) -> tuple[dict[str, str], tuple[str, ...], str]:
    """A check failing in a job whose `[retry]` waits 4 seconds, its build and run-count file."""
    orchestration: dict[str, str] = duckshop_orchestration("python_job_retry")
    job: str = "orchestration/jobs/flaky_export_job.toml"
    orchestration[job] = orchestration[job].replace("delay_seconds = 0", "delay_seconds = 4")
    return (
        {
            "sqlbuild_project.toml": _retry_project_toml(limits),
            "python/nodes/exports/flaky_export/asset.py": (
                _RETRY_EDGE_CASES / "flaky_export_asset.py"
            ).read_text(),
            "python/nodes/exports/flaky_export/checks.py": (
                _RETRY_EDGE_CASES / "flaky_export_checks.py"
            ).read_text(),
            **orchestration,
        },
        ("build", "--select", "job:flaky_export_job"),
        "check_runs",
    )


def interrupt_after_first_call(process: subprocess.Popen[str], calls: Path) -> None:
    """Press Ctrl+C a second after the build's first call, during the retry's wait."""
    while not calls.exists() and process.poll() is None:
        time.sleep(0.1)
    time.sleep(1.0)
    process.send_signal(signal.SIGINT)


def let_build_run(_process: subprocess.Popen[str], _calls: Path) -> None:
    """Leave the build to stop on its own."""


# A project of the several-loads fixture: DuckDB, its landing folder beside the project.
SEVERAL_LOADS_PROJECT_TOML: str = (
    'name = "shop"\nadapter = "duckdb"\n\n'
    '[connection]\ndatabase = "shop.duckdb"\n\n'
    '[connections.landing]\nkind = "filesystem"\nroot = "{root}"\n'
)
# The CSV files the several-loads fixture's `orders` and `customers` loads read.
SEVERAL_LOADS_LANDED: dict[str, str] = {
    "orders/1.csv": "id,amount\n1,10\n2,20\n",
    "customers/1.csv": "id,name\n1,Ada\n2,Grace\n3,Linus\n",
}
# A phase's duration and the tree's branches, which differ with the order loads are listed in.
PLAN_UNORDERED: re.Pattern[str] = re.compile(r"\(\d+\.\d+s\)|[│├└─]")


def several_loads_project(tmp_path: Path, source_files: dict[str, str]) -> Path:
    """A DuckDB project of `source_files` whose `landing` connection reads the fixture's CSVs."""

    landing: Path = prepare_inline_project(
        tmp_path=tmp_path, project_name="landing", repo_files=SEVERAL_LOADS_LANDED
    )
    return prepare_inline_project(
        tmp_path=tmp_path,
        project_name="shop",
        repo_files={
            "sqlbuild_project.toml": SEVERAL_LOADS_PROJECT_TOML.format(root=landing.as_posix()),
            **source_files,
        },
    )


def plan_lines(planned: subprocess.CompletedProcess[str]) -> list[str]:
    """The plan's lines without durations or branches, sorted, since loads are listed in file
    order."""

    return sorted(
        " ".join(line.split()) for line in PLAN_UNORDERED.sub("", planned.stdout).splitlines()
    )


def sqb(project_dir: Path, *command: str) -> subprocess.CompletedProcess[str]:
    """`sqb --no-color <command>` on `project_dir`."""

    return run_sqb(command=("--no-color", *command), project_dir=project_dir)


def compiled_sql_files(project_dir: Path) -> dict[str, str]:
    """Each compiled SQL file under `target/compiled`, by its path there."""

    root: Path = project_dir / "target/compiled"
    return {
        path.relative_to(root).as_posix(): path.read_text(encoding="utf-8")
        for path in sorted(root.rglob("*.sql"))
    }


# The DuckShop edge case whose models read a load's table, deferred to another target.
DEFERRED_READS_FIXTURE: Path = REPO_ROOT / "benchmarks/duckshop/edge_cases/loads/deferred_reads"
# The edge case's models, each reading the source `lake__orders`.
DEFERRED_READS_MODELS: tuple[str, ...] = ("order_totals.sql", "order_ids.sql", "daily_orders.sql")
# No source credentials at all, so a read that lists the lake's files fails.
NO_SOURCE_CREDENTIALS: dict[str, str] = {
    "AWS_ACCESS_KEY_ID": "",
    "AWS_SECRET_ACCESS_KEY": "",
    "AWS_SESSION_TOKEN": "",
    "AWS_SHARED_CREDENTIALS_FILE": "/nonexistent",
    "AWS_CONFIG_FILE": "/nonexistent",
    "AWS_EC2_METADATA_DISABLED": "true",
}


def deferred_reads_project(
    tmp_path: Path, *, sources: tuple[str, str], toml: str, extra_files: dict[str, str]
) -> Path:
    """The edge case's sources file and models, reading the named source, with `extra_files`
    copied from the edge case to their project paths."""

    sources_file, source_name = sources
    files: dict[str, str] = {
        "sqlbuild_project.toml": toml,
        "sql/sources/lake.yml": (DEFERRED_READS_FIXTURE / sources_file).read_text(encoding="utf-8"),
    }
    for name in DEFERRED_READS_MODELS:
        text: str = (DEFERRED_READS_FIXTURE / name).read_text(encoding="utf-8")
        text = text.replace('__source("lake__orders")', f'__source("{source_name}")')
        files[f"sql/models/{name}"] = text.replace(
            "cursor_inputs (lake__orders", f"cursor_inputs ({source_name}"
        )
    for fixture_name, project_path in extra_files.items():
        files[project_path] = (DEFERRED_READS_FIXTURE / fixture_name).read_text(encoding="utf-8")
    return prepare_inline_project(tmp_path=tmp_path, project_name="shop", repo_files=files)


def sqb_without_source_credentials(
    project_dir: Path, *command: str
) -> subprocess.CompletedProcess[str]:
    """`sqb --no-color <command>` on `project_dir`, with no source credentials set."""

    return run_sqb(
        command=("--no-color", *command), project_dir=project_dir, env=NO_SOURCE_CREDENTIALS
    )


def deferred_reads_models(
    db_path: Path, schema: str
) -> tuple[tuple[int, int], tuple[int, ...], tuple[int, ...]]:
    """`order_totals`' row, and the ids `order_ids` and `daily_orders` hold, in `schema`."""

    totals: list[tuple[int, int]] = query_duckdb(
        db_path=db_path, sql=f"SELECT order_count, total_amount FROM {schema}.order_totals"
    )
    order_ids: list[tuple[int]] = query_duckdb(
        db_path=db_path, sql=f"SELECT id FROM {schema}.order_ids ORDER BY id"
    )
    daily_ids: list[tuple[int]] = query_duckdb(
        db_path=db_path, sql=f"SELECT id FROM {schema}.daily_orders ORDER BY id"
    )
    return totals[0], tuple(row[0] for row in order_ids), tuple(row[0] for row in daily_ids)


def tables_named(db_path: Path, name: str) -> tuple[tuple[str, int], ...]:
    """Each schema holding a table called `name`, with its row count, by schema."""

    schemas: list[tuple[str]] = query_duckdb(
        db_path=db_path,
        sql=f"SELECT table_schema FROM information_schema.tables WHERE table_name = '{name}' "
        "ORDER BY 1",
    )
    counts: list[tuple[str, int]] = []
    for (schema,) in schemas:
        rows: list[tuple[int]] = query_duckdb(
            db_path=db_path, sql=f"SELECT count(*) FROM {schema}.{name}"
        )
        counts.append((schema, rows[0][0]))
    return tuple(counts)
