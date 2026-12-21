"""E2E coverage for a DuckDB model's sink delivering into Postgres through SQLLoad."""

from __future__ import annotations

import json
import subprocess
import uuid
from pathlib import Path

import pytest

from tests.e2e.src.sqlbuild.cli.commands.main.postgres._test_types import (
    PostgresExportedDelivery,
    PostgresExportedSinkE2ETestCase,
    PostgresSinkE2ETestCase,
    PostgresSinkGrantE2ETestCase,
    PostgresSinkPlanJsonE2ETestCase,
    PostgresSinkPrivilegeE2ETestCase,
    PostgresWidenedSinkE2ETestCase,
)
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    deliver_into_exported_table,
    execute_postgres_sql,
    fetch_postgres_rows,
    sink_role_project,
)
from tests.e2e.src.sqlbuild.cli.commands.shared.helpers import run_sqb, sink_delivery_project

_ORDERS: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders, write_strategy append{entry})),\n);\n\n"
    "SELECT 1 AS order_id\n"
)
_CUSTOMERS: str = "MODEL (\n  description 'One row per customer',\n  materialized table,\n);\n\nSELECT 1 AS customer_id\n"
_DELIVERED: str = "orders.serving OK"
_WRITTEN: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders{entry})),\n);\n\n"
    "{values}\n"
)
_FIRST_ROWS: str = "SELECT 1 AS order_id, CURRENT_DATE AS ordered_on"
_SECOND_ROWS: str = (
    "SELECT 1 AS order_id, CURRENT_DATE AS ordered_on "
    "UNION ALL SELECT 2 AS order_id, CURRENT_DATE AS ordered_on"
)
_APPEND: str = ", write_strategy append"
_REPLACE: str = ", write_strategy replace"
_MERGE: str = ", write_strategy merge, unique_key [order_id]"
_DELETE_INSERT: str = ", write_strategy delete_insert, replace_key [order_id]"
_CURSOR: str = ", write_strategy append, cursor_column order_id"
_ROLLING: str = (
    ", write_strategy delete_insert, cursor_column ordered_on, lookback '1d', lookback_from now"
)
_REFUSED: str = (
    "[N011] user: {{role}} lacks {privilege} on table {{schema}}.orders to deliver 'orders.serving'"
)
_EXPORTED: str = (
    "MODEL (\n  description 'One row per order',\n  materialized table,\n"
    "  sinks ((to serving, table orders{entry})),\n);\n\n"
    "SELECT 1 AS order_id UNION ALL SELECT 7 AS order_id\n"
)
_BUILD: tuple[str, ...] = ("build",)
_FULL_REFRESH: tuple[str, ...] = ("build", "--full-refresh")


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresSinkE2ETestCase(
            description="a build delivers the model's rows into Postgres",
            sink_entry="",
            builds=(_BUILD,),
            expected_exit_codes=(0,),
            expected_fragment=_DELIVERED,
            expected_rows=((1,),),
        ),
        PostgresSinkE2ETestCase(
            description="a second build appends the model's rows again",
            sink_entry="",
            builds=(_BUILD, _BUILD),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (1,)),
        ),
        PostgresSinkE2ETestCase(
            description="a full refresh reloads the Postgres sink in place",
            sink_entry="",
            builds=(_BUILD, _FULL_REFRESH),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=((1,),),
        ),
        PostgresSinkE2ETestCase(
            description="a plan of a full refresh that reloads a Postgres sink succeeds",
            sink_entry="",
            builds=(_BUILD, ("plan", "--full-refresh")),
            expected_exit_codes=(0, 0),
            expected_fragment="orders sink serving · reload (full refresh)",
            expected_rows=((1,),),
        ),
        PostgresSinkE2ETestCase(
            description="full_refresh false keeps the sink's append on a full refresh",
            sink_entry=", full_refresh false",
            builds=(_BUILD, _FULL_REFRESH),
            expected_exit_codes=(0, 0),
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (1,)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_postgres_sink_when_building_then_sqlload_delivers_or_reloads_it(
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
    sink_schema: str,
    test_case: PostgresSinkE2ETestCase,
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "postgres", **postgres_e2e_config},
        sink_keys=f'loader_schema = "{sink_schema}"\n',
        model_sql=_ORDERS.format(entry=test_case.sink_entry),
    )

    table_oid: str = f"SELECT '{sink_schema}.orders'::regclass::oid"
    runs: list[subprocess.CompletedProcess[str]] = []
    oids: list[tuple[tuple[object, ...], ...]] = []
    for argv in test_case.builds:
        runs.append(run_sqb(command=("--no-color", *argv), project_dir=project_dir))
        oids.append(fetch_postgres_rows(sql=table_oid, config=postgres_e2e_config))
    output: str = " ".join((runs[-1].stdout + runs[-1].stderr).split())
    rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
        sql=f"SELECT order_id FROM {sink_schema}.orders", config=postgres_e2e_config
    )

    assert tuple(run.returncode for run in runs) == test_case.expected_exit_codes, output
    assert test_case.expected_fragment in output, output
    assert rows == test_case.expected_rows, output
    assert oids == [oids[0]] * len(oids), "every build keeps the table SQLLoad first created"


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresWidenedSinkE2ETestCase(
            description="a full refresh refills the sink in place with the model's new column",
            command=_FULL_REFRESH,
            expected_rows=((2, "x"),),
        ),
        PostgresWidenedSinkE2ETestCase(
            description="a build appends with the model's new column added to the sink's table",
            command=_BUILD,
            expected_rows=((1, None), (2, "x")),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_model_that_gained_a_column_when_its_postgres_sink_builds_then_the_table_gains_it(
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
    sink_schema: str,
    test_case: PostgresWidenedSinkE2ETestCase,
) -> None:
    project_dir: Path = sink_delivery_project(
        tmp_path=tmp_path,
        destination={"kind": "postgres", **postgres_e2e_config},
        sink_keys=f'loader_schema = "{sink_schema}"\n',
        model_sql=_ORDERS.format(entry=""),
    )
    reader: str = f"{sink_schema}_reader"
    table_oid: str = f"SELECT '{sink_schema}.orders'::regclass::oid"

    try:
        first: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", "build"), project_dir=project_dir
        )
        assert first.returncode == 0, first.stdout + first.stderr
        before: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            sql=table_oid, config=postgres_e2e_config
        )
        execute_postgres_sql(
            sql=(
                f"CREATE ROLE {reader}; GRANT USAGE ON SCHEMA {sink_schema} TO {reader}; "
                f"GRANT SELECT ON {sink_schema}.orders TO {reader}"
            ),
            config=postgres_e2e_config,
        )
        (project_dir / "sql/models/orders.sql").write_text(
            _ORDERS.replace("SELECT 1 AS order_id", "SELECT 2 AS order_id, 'x' AS kind").format(
                entry=""
            ),
            encoding="utf-8",
        )
        second: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", *test_case.command), project_dir=project_dir
        )
        output: str = " ".join((second.stdout + second.stderr).split())
        rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            sql=f"SELECT order_id, kind FROM {sink_schema}.orders ORDER BY order_id",
            config=postgres_e2e_config,
        )
        after: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            sql=f"{table_oid}, has_table_privilege('{reader}', '{sink_schema}.orders', 'SELECT')",
            config=postgres_e2e_config,
        )

        assert second.returncode == 0, output
        assert _DELIVERED in output, output
        assert rows == test_case.expected_rows, output
        assert after == ((before[0][0], True),), output
    finally:
        execute_postgres_sql(
            sql=f"DROP SCHEMA IF EXISTS {sink_schema} CASCADE; DROP ROLE IF EXISTS {reader}",
            config=postgres_e2e_config,
        )


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresSinkPrivilegeE2ETestCase(
            description="a plan of a reload the sink's role can't delete from shows N011",
            grants="INSERT",
            command=("plan", "--full-refresh"),
            expected_exit_code=0,
            expected_fragments=("N011", "lacks DELETE on table {schema}.orders", "user: {role}"),
            expected_rows=((1,),),
        ),
        PostgresSinkPrivilegeE2ETestCase(
            description="a reload the sink's role can't delete from is refused before it runs",
            grants="INSERT",
            command=_FULL_REFRESH,
            expected_exit_code=1,
            expected_fragments=(
                "N011",
                "lacks DELETE on table {schema}.orders",
                "user: {role}",
                "orders OK",
                "customers OK",
            ),
            expected_rows=((1,),),
        ),
        PostgresSinkPrivilegeE2ETestCase(
            description="a sink selected alone, which delivers its existing table, is refused",
            grants="SELECT",
            command=(*_FULL_REFRESH, "--select", "sink:orders.serving"),
            expected_exit_code=1,
            expected_fragments=(
                "from the existing table",
                "N011",
                "lacks INSERT on table {schema}.orders",
                "user: {role}",
            ),
            expected_rows=((1,),),
        ),
        PostgresSinkPrivilegeE2ETestCase(
            description="a reload the sink's role can delete from delivers",
            grants="INSERT, DELETE",
            command=_FULL_REFRESH,
            expected_exit_code=0,
            expected_fragments=(_DELIVERED,),
            expected_rows=((1,),),
        ),
        PostgresSinkPrivilegeE2ETestCase(
            description="an append through an insert-only role delivers",
            grants="INSERT",
            command=_BUILD,
            expected_exit_code=0,
            expected_fragments=(_DELIVERED,),
            expected_rows=((1,), (1,)),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_sink_role_lacking_privileges_when_building_then_only_that_sink_is_refused(
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
    sink_schema: str,
    test_case: PostgresSinkPrivilegeE2ETestCase,
) -> None:
    role: str = f"sqb_sink_{uuid.uuid4().hex[:8]}"
    model_sql: str = _ORDERS.format(entry="")
    project_dir: Path = sink_role_project(
        tmp_path=tmp_path,
        config=postgres_e2e_config,
        place=(sink_schema, role),
        grants=f"GRANT {test_case.grants} ON {sink_schema}.orders TO {role};",
        models=(model_sql, model_sql, {"customers.sql": _CUSTOMERS}),
    )
    try:
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", *test_case.command), project_dir=project_dir
        )
        output: str = " ".join((result.stdout + result.stderr).split())
        rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            sql=f"SELECT order_id FROM {sink_schema}.orders", config=postgres_e2e_config
        )

        assert result.returncode == test_case.expected_exit_code, output
        for fragment in test_case.expected_fragments:
            assert fragment.format(schema=sink_schema, role=role) in output, output
        assert rows == test_case.expected_rows, output
    finally:
        execute_postgres_sql(
            sql=f"DROP OWNED BY {role}; DROP ROLE {role};", config=postgres_e2e_config
        )


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresSinkPlanJsonE2ETestCase(
            description="a plan --json of a reload the sink's role can't delete from warns N011",
            grants="INSERT",
            command=("plan", "--full-refresh", "--json"),
            expected_warning=(
                "N011",
                "error",
                "orders.serving",
                "user: {role} lacks DELETE on table {schema}.orders to deliver 'orders.serving'",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_sink_role_lacking_delete_when_planning_json_then_its_n011_is_a_warning(
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
    sink_schema: str,
    test_case: PostgresSinkPlanJsonE2ETestCase,
) -> None:
    role: str = f"sqb_sink_{uuid.uuid4().hex[:8]}"
    model_sql: str = _ORDERS.format(entry="")
    project_dir: Path = sink_role_project(
        tmp_path=tmp_path,
        config=postgres_e2e_config,
        place=(sink_schema, role),
        grants=f"GRANT {test_case.grants} ON {sink_schema}.orders TO {role};",
        models=(model_sql, model_sql, {}),
    )
    try:
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=test_case.command, project_dir=project_dir
        )
        warnings: list[dict[str, object]] = json.loads(result.stdout)["warnings"]

        assert result.returncode == 0, result.stderr
        assert tuple(
            part.format(schema=sink_schema, role=role) for part in test_case.expected_warning
        ) in [
            (warning["code"], warning["severity"], warning["model_name"], warning["message"])
            for warning in warnings
        ], result.stdout
    finally:
        execute_postgres_sql(
            sql=f"DROP OWNED BY {role}; DROP ROLE {role};", config=postgres_e2e_config
        )


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresSinkGrantE2ETestCase(
            description="an append sink with exactly its grants delivers",
            sink_entry=_APPEND,
            grant_statement="GRANT INSERT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (1,), (2,)),
        ),
        PostgresSinkGrantE2ETestCase(
            description="an append sink without INSERT is refused",
            sink_entry=_APPEND,
            grant_statement="",
            command=_BUILD,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="INSERT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded append sink with exactly its grants delivers",
            sink_entry=_APPEND,
            grant_statement="GRANT DELETE, INSERT ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,)),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded append sink without DELETE is refused",
            sink_entry=_APPEND,
            grant_statement="GRANT INSERT ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="DELETE"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded append sink without INSERT is refused",
            sink_entry=_APPEND,
            grant_statement="GRANT DELETE ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="INSERT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a replace sink with exactly its grants delivers",
            sink_entry=_REPLACE,
            grant_statement="GRANT DELETE, INSERT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,)),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a replace sink without DELETE is refused",
            sink_entry=_REPLACE,
            grant_statement="GRANT INSERT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="DELETE"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a replace sink without INSERT is refused",
            sink_entry=_REPLACE,
            grant_statement="GRANT DELETE ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="INSERT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded replace sink with exactly its grants delivers",
            sink_entry=_REPLACE,
            grant_statement="GRANT DELETE, INSERT ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,)),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded replace sink without DELETE is refused",
            sink_entry=_REPLACE,
            grant_statement="GRANT INSERT ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="DELETE"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded replace sink without INSERT is refused",
            sink_entry=_REPLACE,
            grant_statement="GRANT DELETE ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="INSERT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a merge sink with exactly its grants delivers",
            sink_entry=_MERGE,
            grant_statement="GRANT INSERT, SELECT, UPDATE ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,)),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a merge sink without INSERT is refused",
            sink_entry=_MERGE,
            grant_statement="GRANT SELECT, UPDATE ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="INSERT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a merge sink without SELECT is refused",
            sink_entry=_MERGE,
            grant_statement="GRANT INSERT, UPDATE ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="SELECT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a merge sink without UPDATE is refused",
            sink_entry=_MERGE,
            grant_statement="GRANT INSERT, SELECT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="UPDATE"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded merge sink with exactly its grants delivers",
            sink_entry=_MERGE,
            grant_statement="GRANT DELETE, INSERT ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,)),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded merge sink without DELETE is refused",
            sink_entry=_MERGE,
            grant_statement="GRANT INSERT ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="DELETE"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded merge sink without INSERT is refused",
            sink_entry=_MERGE,
            grant_statement="GRANT DELETE ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="INSERT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a delete_insert sink with exactly its grants delivers",
            sink_entry=_DELETE_INSERT,
            grant_statement="GRANT DELETE, INSERT, SELECT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,)),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a delete_insert sink without DELETE is refused",
            sink_entry=_DELETE_INSERT,
            grant_statement="GRANT INSERT, SELECT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="DELETE"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a delete_insert sink without INSERT is refused",
            sink_entry=_DELETE_INSERT,
            grant_statement="GRANT DELETE, SELECT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="INSERT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a delete_insert sink without SELECT is refused",
            sink_entry=_DELETE_INSERT,
            grant_statement="GRANT DELETE, INSERT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="SELECT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded delete_insert sink with exactly its grants delivers",
            sink_entry=_DELETE_INSERT,
            grant_statement="GRANT DELETE, INSERT ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,)),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded delete_insert sink without DELETE is refused",
            sink_entry=_DELETE_INSERT,
            grant_statement="GRANT INSERT ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="DELETE"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded delete_insert sink without INSERT is refused",
            sink_entry=_DELETE_INSERT,
            grant_statement="GRANT DELETE ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="INSERT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a cursor append sink with exactly its grants delivers",
            sink_entry=_CURSOR,
            grant_statement="GRANT INSERT, SELECT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,)),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a cursor append sink without INSERT is refused",
            sink_entry=_CURSOR,
            grant_statement="GRANT SELECT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="INSERT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a cursor append sink without SELECT is refused",
            sink_entry=_CURSOR,
            grant_statement="GRANT INSERT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="SELECT"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a rolling-window delete_insert, which never reads the cursor's "
            "maximum, delivers with exactly its grants",
            sink_entry=_ROLLING,
            grant_statement="GRANT DELETE, INSERT, SELECT ON {schema}.orders TO {role};",
            command=_BUILD,
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,)),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded cursor append sink with exactly its grants delivers",
            sink_entry=_CURSOR,
            grant_statement="GRANT DELETE, INSERT ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=0,
            expected_fragment=_DELIVERED,
            expected_rows=((1,), (2,)),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded cursor append sink without DELETE is refused",
            sink_entry=_CURSOR,
            grant_statement="GRANT INSERT ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="DELETE"),
            expected_rows=((1,),),
        ),
        PostgresSinkGrantE2ETestCase(
            description="a reloaded cursor append sink without INSERT is refused",
            sink_entry=_CURSOR,
            grant_statement="GRANT DELETE ON {schema}.orders TO {role};",
            command=_FULL_REFRESH,
            expected_exit_code=1,
            expected_fragment=_REFUSED.format(privilege="INSERT"),
            expected_rows=((1,),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_sink_role_with_some_grants_when_building_then_it_delivers_only_with_all_it_uses(
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
    sink_schema: str,
    test_case: PostgresSinkGrantE2ETestCase,
) -> None:
    role: str = f"sqb_sink_{uuid.uuid4().hex[:8]}"
    project_dir: Path = sink_role_project(
        tmp_path=tmp_path,
        config=postgres_e2e_config,
        place=(sink_schema, role),
        grants=test_case.grant_statement.format(schema=sink_schema, role=role),
        models=(
            _WRITTEN.format(entry=test_case.sink_entry, values=_FIRST_ROWS),
            _WRITTEN.format(entry=test_case.sink_entry, values=_SECOND_ROWS),
            {},
        ),
    )
    try:
        result: subprocess.CompletedProcess[str] = run_sqb(
            command=("--no-color", *test_case.command), project_dir=project_dir
        )
        output: str = " ".join((result.stdout + result.stderr).split())
        rows: tuple[tuple[object, ...], ...] = fetch_postgres_rows(
            sql=f"SELECT order_id FROM {sink_schema}.orders ORDER BY order_id",
            config=postgres_e2e_config,
        )

        assert result.returncode == test_case.expected_exit_code, output
        assert test_case.expected_fragment.format(schema=sink_schema, role=role) in output, output
        assert rows == test_case.expected_rows, output
    finally:
        execute_postgres_sql(
            sql=f"DROP OWNED BY {role}; DROP ROLE {role};", config=postgres_e2e_config
        )


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresExportedSinkE2ETestCase(
            description="an append adds the model's rows beside the exporter's",
            sink_entry=", write_strategy append",
            expected_rows=((1,), (7,), (7,)),
        ),
        PostgresExportedSinkE2ETestCase(
            description="a merge upserts on the exporter's unique index, adding key 1",
            sink_entry=", write_strategy merge, unique_key [order_id]",
            expected_rows=((1,), (7,)),
            order_id_column="order_id INTEGER NOT NULL UNIQUE",
        ),
        PostgresExportedSinkE2ETestCase(
            description="a keyed delete_insert replaces key 7's rows and adds key 1",
            sink_entry=", write_strategy delete_insert, replace_key [order_id]",
            expected_rows=((1,), (7,)),
        ),
        PostgresExportedSinkE2ETestCase(
            description="a replace refills the table in place",
            sink_entry=", write_strategy replace",
            expected_rows=((1,), (7,)),
        ),
        PostgresExportedSinkE2ETestCase(
            description="a full refresh refills the table in place",
            sink_entry=", write_strategy append",
            expected_rows=((1,), (7,)),
            command=_FULL_REFRESH,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_exporter_made_table_when_a_sink_delivers_into_it_then_postgres_loads_it_in_place(
    tmp_path: Path,
    postgres_e2e_config: dict[str, object],
    sink_schema: str,
    test_case: PostgresExportedSinkE2ETestCase,
) -> None:
    delivery: PostgresExportedDelivery = deliver_into_exported_table(
        tmp_path=tmp_path,
        config=postgres_e2e_config,
        schema=sink_schema,
        model_sql=_EXPORTED.format(entry=test_case.sink_entry),
        exporter=(test_case.order_id_column, test_case.command),
    )

    assert delivery.exit_code == 0, delivery.output
    assert _DELIVERED in delivery.output, delivery.output
    assert delivery.rows == test_case.expected_rows, delivery.output
    assert delivery.metadata_columns == (), delivery.output
    assert delivery.bi_reads, "the BI role keeps its grant"
    assert delivery.same_table, "Postgres loads the exporter's table in place"
