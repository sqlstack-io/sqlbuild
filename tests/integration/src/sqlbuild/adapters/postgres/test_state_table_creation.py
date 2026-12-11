from __future__ import annotations

import itertools
import threading
from typing import Any

import pytest

from sqlbuild._native import statement_metadata_effect
from sqlbuild.adapter.relations.models import StatementMetadataEffect
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from tests.integration.src.sqlbuild.adapters.postgres._test_types import (
    AwkwardStateSchemaTestCase,
    CachedStateDdlTestCase,
    ConcurrentStateTableTestCase,
    HeldCreateLockTestCase,
)
from tests.integration.src.sqlbuild.adapters.postgres.helpers import (
    build_unique_schema_name,
    fetch_rows,
    state_statements,
    statements_wait,
)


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
            statements, created = state_statements(adapter, schema)
            start: threading.Barrier = threading.Barrier(test_case.connections)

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

            threads: list[threading.Thread] = [
                threading.Thread(target=create, args=(conn,)) for conn in connections
            ]
            for thread in threads:
                thread.start()
            for thread in threads:
                thread.join()
            tables: tuple[tuple[object, ...], ...] = fetch_rows(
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
        ),
        AwkwardStateSchemaTestCase(
            description="an unquoted schema name ending in the lock's dollar tag without its `$`",
            schema="sqb_state_a$sqlbuild",
        ),
        AwkwardStateSchemaTestCase(
            description="an unquoted schema name starting with the lock's dollar tag without its `$`",
            schema="sqlbuild$sqb_state",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_an_awkward_schema_name_when_creating_its_state_tables_then_each_is_created(
    test_case: AwkwardStateSchemaTestCase, adapter: PostgresAdapter, connection: Any
) -> None:
    statements: tuple[str, ...]
    expected_tables: int
    statements, expected_tables = state_statements(adapter, test_case.schema)
    try:
        for statement in statements:
            adapter.execute(connection=connection, sql=statement)
        name: str = test_case.schema.strip('"').replace("'", "''")
        tables: tuple[tuple[object, ...], ...] = fetch_rows(
            adapter=adapter,
            connection=connection,
            sql=f"SELECT count(*) FROM pg_tables WHERE schemaname = '{name}'",
        )
    finally:
        adapter.execute(
            connection=connection, sql=f"DROP SCHEMA IF EXISTS {test_case.schema} CASCADE"
        )

    assert (tables[0][0] == expected_tables) == test_case.expected_every_table_created


@pytest.mark.parametrize(
    "test_case",
    [
        CachedStateDdlTestCase(
            description="plain schema name",
            schema="sqb_state_cache",
            expected_invalidating_statements=(),
        ),
        CachedStateDdlTestCase(
            description="schema name holding the lock's dollar tags, so the tags are numbered",
            schema='"sqb_$sqlbuild$_$sqlbuild_ddl$"',
            expected_invalidating_statements=(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_state_ddl_when_the_relation_cache_reads_it_then_only_its_table_changes(
    test_case: CachedStateDdlTestCase, adapter: PostgresAdapter
) -> None:
    statements: tuple[str, ...]
    expected_tables: int
    statements, expected_tables = state_statements(adapter, test_case.schema)
    effects: list[StatementMetadataEffect] = [
        statement_metadata_effect(statement) for statement in statements
    ]

    assert (
        tuple(itertools.compress(statements, (effect.invalidates_all for effect in effects)))
        == test_case.expected_invalidating_statements
    )
    assert sum(bool(effect.relation_names) for effect in effects) == expected_tables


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

    try:
        state_ddl_waits: bool = statements_wait(
            adapter=adapter,
            connection=connection,
            statements=(
                adapter.render_create_consumption_table_sql(database=None, schema=postgres_schema),
            ),
        )
        model_ddl_waits: bool = statements_wait(
            adapter=adapter,
            connection=connection,
            statements=(
                *adapter.render_create_table_as(
                    destination=f"{postgres_schema}._sqlbuild_consumption_model",
                    sql="SELECT 1 AS id",
                ),
                *adapter.render_create_view_as(
                    destination=f"{postgres_schema}.orders_view", sql="SELECT 1 AS id"
                ),
            ),
        )
    finally:
        adapter.close(holder)

    assert (state_ddl_waits, model_ddl_waits) == (
        test_case.expected_state_ddl_waits,
        test_case.expected_model_ddl_waits,
    )
