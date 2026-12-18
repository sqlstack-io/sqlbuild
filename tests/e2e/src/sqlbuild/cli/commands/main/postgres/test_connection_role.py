"""PostgreSQL e2e: a connection's role owns what it builds, and its lost runs still cancel."""

from __future__ import annotations

import threading
import time
from typing import Any

import psycopg
import pytest
from psycopg import sql
from psycopg.conninfo import make_conninfo

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapter.contract.models import RunStatementsCancellation
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from tests.e2e.src.sqlbuild.cli.commands.main.postgres.helpers import (
    build_unique_schema_name,
    cleanup_postgres_schema,
    create_login_role,
    execute_postgres_sql,
    fetch_postgres_rows,
)

_LOGIN: str = "role_login"
_ROLE: str = "Transformer"
_RUN_ID: str = "role-run"


@pytest.fixture
def role_config(postgres_e2e_config: dict[str, object]) -> Any:
    schema: str = build_unique_schema_name(prefix="role")
    create_login_role(role=_LOGIN, config=postgres_e2e_config)
    execute_postgres_sql(
        sql=(
            f'DO $$ BEGIN CREATE ROLE "{_ROLE}" NOLOGIN; '
            "EXCEPTION WHEN duplicate_object THEN NULL; END $$; "
            f'GRANT "{_ROLE}" TO {_LOGIN}; '
            f'CREATE SCHEMA {schema} AUTHORIZATION "{_ROLE}"'
        ),
        config=postgres_e2e_config,
    )
    login: dict[str, object] = {**postgres_e2e_config, "user": _LOGIN, "password": _LOGIN}
    yield schema, {**login, "role": _ROLE}, login
    cleanup_postgres_schema(schema_name=schema, config=postgres_e2e_config)


def test_given_a_role_when_building_then_the_role_owns_the_table(
    role_config: tuple[str, dict[str, object], dict[str, object]],
) -> None:
    schema, config, _ = role_config

    execute_postgres_sql(sql=f"CREATE TABLE {schema}.built (id int)", config=config)

    assert fetch_postgres_rows(
        sql=f"SELECT tableowner FROM pg_tables WHERE schemaname = '{schema}'", config=config
    ) == ((_ROLE,),)


def test_given_a_role_named_in_another_case_when_connecting_then_the_error_names_the_role(
    role_config: tuple[str, dict[str, object], dict[str, object]],
    postgres_e2e_config: dict[str, object],
) -> None:
    _, _, login = role_config
    execute_postgres_sql(
        sql="DO $$ BEGIN CREATE ROLE analyst NOLOGIN; "
        "EXCEPTION WHEN duplicate_object THEN NULL; END $$",
        config=postgres_e2e_config,
    )

    with pytest.raises(AdapterUserError) as raised:
        PostgresAdapter().connect({**login, "role": "Analyst"})

    assert (raised.value.code, raised.value.message) == (
        "A404",
        'role "Analyst" does not exist; Postgres role names are case-sensitive here, '
        'did you mean "analyst"?',
    )


@pytest.mark.parametrize("login_default", [False, True], ids=["config_role", "login_default_role"])
def test_given_a_role_when_cancelling_a_lost_runs_statements_then_they_stop(
    role_config: tuple[str, dict[str, object], dict[str, object]],
    postgres_e2e_config: dict[str, object],
    login_default: bool,
) -> None:
    _, config, login = role_config
    if login_default:
        execute_postgres_sql(
            sql=f'ALTER ROLE {_LOGIN} SET role = "{_ROLE}"', config=postgres_e2e_config
        )
        config = login
    outcome: list[str] = []

    def sleep() -> None:
        keys: dict[str, Any] = {key: value for key, value in login.items() if key != "role"}
        conninfo: str = make_conninfo(**keys, application_name=f"sqlbuild-{_RUN_ID}")
        with psycopg.connect(conninfo, autocommit=True) as connection:
            connection.execute(sql.SQL("SET ROLE {}").format(sql.Identifier(_ROLE)))
            try:
                connection.execute("SELECT pg_sleep(60)")
                outcome.append("finished")
            except psycopg.errors.QueryCanceled:
                outcome.append("cancelled")

    sleeper: threading.Thread = threading.Thread(target=sleep)
    sleeper.start()
    time.sleep(2)
    adapter: PostgresAdapter = PostgresAdapter()
    connection: Any = adapter.connect(dict(config))
    try:
        result: RunStatementsCancellation = adapter.cancel_run_statements(
            connection=connection, run_id=_RUN_ID, principal=None, untagged_statements=0
        )
    finally:
        adapter.close(connection)
        execute_postgres_sql(sql=f"ALTER ROLE {_LOGIN} RESET role", config=postgres_e2e_config)
    sleeper.join(timeout=30)

    assert (result.confirmed, result.cancelled, outcome) == (True, 1, ["cancelled"])
