from __future__ import annotations

import re
import threading
from typing import Any

import pytest

from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from tests.integration.src.sqlbuild.adapters.postgres._test_types import (
    AwkwardStateSchemaTestCase,
    ConcurrentStateTableTestCase,
    HeldCreateLockTestCase,
)
from tests.integration.src.sqlbuild.adapters.postgres.helpers import (
    build_unique_schema_name,
    fetch_rows,
)

# Every state table and index SQLBuild creates in a target, by the renderer that writes its DDL;
# tables come before their indexes.
_STATE_RENDERER = re.compile(r"render_create_\w+_(table_sql|index_sqls)")


def _state_statements(adapter: PostgresAdapter, schema: str) -> tuple[tuple[str, ...], int]:
    """The schema, then each state table and its indexes, as a first run creates them; and how
    many tables they create."""

    statements: list[str] = list(adapter.render_create_schema(database=None, schema=schema))
    tables: int = 0
    for kind in ("table_sql", "index_sqls"):
        for name in sorted(dir(adapter)):
            match: re.Match[str] | None = _STATE_RENDERER.fullmatch(name)
            if match is not None and match.group(1) == kind:
                rendered: str | tuple[str, ...] = getattr(adapter, name)(
                    database=None, schema=schema
                )
                created: tuple[str, ...] = (rendered,) if isinstance(rendered, str) else rendered
                statements.extend(statement for statement in created if statement)
                tables += kind == "table_sql" and bool(rendered)
    return tuple(statements), tables


@pytest.mark.parametrize(
    "test_case",
    [
        ConcurrentStateTableTestCase(
            description="eight first runs create one fresh schema's state tables at once",
            connections=8,
            rounds=5,
            expected_failures=(),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_fresh_schema_when_several_runs_create_its_state_tables_at_once_then_none_fails(
    test_case: ConcurrentStateTableTestCase,
    adapter: PostgresAdapter,
    postgres_container_config: dict[str, object],
    connection: Any,
) -> None:
    connections: list[Any] = [
        adapter.connect(dict(postgres_container_config)) for _ in range(test_case.connections)
    ]
    failures: list[str] = []
    schemas: list[str] = []
    try:
        for _ in range(test_case.rounds):
            schema: str = build_unique_schema_name(prefix="sqb_state_race")
            schemas.append(schema)
            statements: tuple[str, ...]
            created: int
            statements, created = _state_statements(adapter, schema)
            start = threading.Barrier(test_case.connections)

            def create(
                conn: Any,
                statements: tuple[str, ...] = statements,
                start: threading.Barrier = start,
            ) -> None:
                start.wait()
                try:
                    for statement in statements:
                        adapter.execute(connection=conn, sql=statement)
                except Exception as error:  # noqa: BLE001 - every failure is the finding
                    failures.append(f"{type(error).__name__}: {error}".splitlines()[0])

            threads = [threading.Thread(target=create, args=(conn,)) for conn in connections]
            for thread in threads:
                thread.start()
            for thread in threads:
                thread.join()
            tables = fetch_rows(
                adapter=adapter,
                connection=connection,
                sql=f"SELECT count(*) FROM pg_tables WHERE schemaname = '{schema}'",
            )
            assert tables[0][0] == created, schema
    finally:
        for schema in schemas:
            adapter.execute(connection=connection, sql=f"DROP SCHEMA IF EXISTS {schema} CASCADE")
        for conn in connections:
            adapter.close(conn)

    assert tuple(failures) == test_case.expected_failures


@pytest.mark.parametrize(
    "test_case",
    [
        AwkwardStateSchemaTestCase(
            description="a quoted schema name holding $$, a quote and the lock's own dollar tag",
            schema='"sqb_state_$$_it\'s_$sqlbuild$"',
        )
    ],
    ids=lambda case: case.description,
)
def test_given_an_awkward_schema_name_when_creating_its_state_tables_then_each_is_created(
    test_case: AwkwardStateSchemaTestCase, adapter: PostgresAdapter, connection: Any
) -> None:
    statements: tuple[str, ...]
    expected_tables: int
    statements, expected_tables = _state_statements(adapter, test_case.schema)
    try:
        for statement in statements:
            adapter.execute(connection=connection, sql=statement)
        name: str = test_case.schema.strip('"').replace("'", "''")
        tables = fetch_rows(
            adapter=adapter,
            connection=connection,
            sql=f"SELECT count(*) FROM pg_tables WHERE schemaname = '{name}'",
        )
    finally:
        adapter.execute(
            connection=connection, sql=f"DROP SCHEMA IF EXISTS {test_case.schema} CASCADE"
        )

    assert tables[0][0] == expected_tables


@pytest.mark.parametrize(
    "test_case",
    [
        HeldCreateLockTestCase(
            description="another session creating the consumption table holds back only state DDL",
            held_key="{schema}._sqlbuild_consumption",
            expected_state_ddl_waits=True,
            expected_model_ddl_waits=False,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_another_session_creating_a_state_table_when_a_run_writes_ddl_then_only_state_ddl_waits(
    test_case: HeldCreateLockTestCase,
    adapter: PostgresAdapter,
    postgres_container_config: dict[str, object],
    postgres_schema: str,
    connection: Any,
) -> None:
    holder: Any = adapter.connect(dict(postgres_container_config))
    key: str = test_case.held_key.format(schema=postgres_schema)
    adapter.execute(
        connection=holder,
        sql=f"SELECT pg_advisory_lock(hashtext('sqlbuild'), hashtext('{key}'))",
    )
    adapter.execute(connection=connection, sql="SET lock_timeout = '1s'")

    def waits(statements: tuple[str, ...]) -> bool:
        try:
            for statement in statements:
                adapter.execute(connection=connection, sql=statement)
        except Exception as error:  # noqa: BLE001 - a lock timeout is the only expected failure
            assert "lock timeout" in str(error), error
            return True
        return False

    try:
        state_ddl_waits: bool = waits(
            (adapter.render_create_consumption_table_sql(database=None, schema=postgres_schema),)
        )
        model_ddl_waits: bool = waits(
            (
                *adapter.render_create_table_as(
                    destination=f"{postgres_schema}._sqlbuild_consumption_model",
                    sql="SELECT 1 AS id",
                ),
                *adapter.render_create_view_as(
                    destination=f"{postgres_schema}.orders_view", sql="SELECT 1 AS id"
                ),
            )
        )
    finally:
        adapter.close(holder)

    assert (state_ddl_waits, model_ddl_waits) == (
        test_case.expected_state_ddl_waits,
        test_case.expected_model_ddl_waits,
    )
