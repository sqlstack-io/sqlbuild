from __future__ import annotations

import pytest

from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapters.motherduck.classes.motherduck_adapter import MotherDuckAdapter
from sqlbuild.adapters.motherduck.constants import MOTHERDUCK_UNSUPPORTED_DUCKDB_HELP
from tests.unit.src.sqlbuild.adapters.motherduck._test_types import (
    MotherDuckAdapterDefaultsTestCase,
    MotherDuckConnectErrorTestCase,
    MotherDuckConnectionDatabaseTestCase,
    MotherDuckPruneSqlTestCase,
    MotherDuckReadOnlyTestCase,
)
from tests.unit.src.sqlbuild.adapters.motherduck.helpers import (
    FakeDuckDbModule,
    install_failing_fake_duckdb_module,
    install_fake_duckdb_module,
)


@pytest.mark.parametrize(
    "test_case",
    [
        MotherDuckReadOnlyTestCase(
            description="refuses read-only access before opening a writable session",
            config={"database": "analytics", "read_only": True},
            expected_error="read_only",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_read_only_when_connecting_then_refuses_before_opening_motherduck(
    test_case: MotherDuckReadOnlyTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    fake_duckdb: FakeDuckDbModule = install_fake_duckdb_module(monkeypatch)

    with pytest.raises(AdapterUserError, match=test_case.expected_error):
        MotherDuckAdapter().connect(test_case.config)

    assert fake_duckdb.connected_databases == []


@pytest.mark.parametrize(
    "test_case",
    [
        MotherDuckConnectionDatabaseTestCase(
            description="explicit writable access opens the named database",
            config={"database": "analytics", "read_only": False},
            expected_database="md:analytics",
        ),
        MotherDuckConnectionDatabaseTestCase(
            description="defaults to the MotherDuck account connection",
            config={},
            expected_database="md:",
        ),
        MotherDuckConnectionDatabaseTestCase(
            description="prefixes bare database names with md scheme",
            config={"database": "analytics"},
            expected_database="md:analytics",
        ),
        MotherDuckConnectionDatabaseTestCase(
            description="preserves explicit md connection strings",
            config={"database": "md:analytics"},
            expected_database="md:analytics",
        ),
        MotherDuckConnectionDatabaseTestCase(
            description="adds token as MotherDuck connection parameter",
            config={"database": "analytics", "token": "token with space"},
            expected_database="md:analytics?motherduck_token=token+with+space",
        ),
        MotherDuckConnectionDatabaseTestCase(
            description="appends token to existing connection parameters",
            config={"database": "md:analytics?custom=1", "token": "secret"},
            expected_database="md:analytics?custom=1&motherduck_token=secret",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_connection_config_when_connecting_then_uses_motherduck_database(
    test_case: MotherDuckConnectionDatabaseTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    adapter: MotherDuckAdapter = MotherDuckAdapter()
    fake_duckdb: FakeDuckDbModule = install_fake_duckdb_module(monkeypatch)

    adapter.connect(test_case.config)

    assert fake_duckdb.connected_databases == [test_case.expected_database]


@pytest.mark.parametrize(
    "test_case",
    [
        MotherDuckConnectErrorTestCase(
            description="an unsupported DuckDB version is reported with what to do",
            connect_error=(
                'Initialization function "motherduck_duckdb_cpp_init" threw an exception: '
                '"Your DuckDB version (v2.0.0) is not yet supported by MotherDuck."'
            ),
            expected_error_type="AdapterUserError",
            expected_help=MOTHERDUCK_UNSUPPORTED_DUCKDB_HELP,
            expected_message_fragment="Your DuckDB version (v2.0.0) is not yet supported by MotherDuck.",
        ),
        MotherDuckConnectErrorTestCase(
            description="the extension's current wording of an unsupported version gets the help",
            connect_error=(
                'Initialization function "motherduck_duckdb_cpp_init" threw an exception: '
                '"Your DuckDB version (v2.0.0) is not supported by MotherDuck. '
                'Please upgrade your DuckDB to v2.0.1."'
            ),
            expected_error_type="AdapterUserError",
            expected_help=MOTHERDUCK_UNSUPPORTED_DUCKDB_HELP,
            expected_message_fragment="Please upgrade your DuckDB to v2.0.1.",
        ),
        MotherDuckConnectErrorTestCase(
            description="another error that mentions MotherDuck support is raised unchanged",
            connect_error="Catalog Error: ATTACH with this option is not supported by MotherDuck",
            expected_error_type="FakeDuckDbError",
            expected_help=None,
            expected_message_fragment="ATTACH with this option is not supported by MotherDuck",
        ),
        MotherDuckConnectErrorTestCase(
            description="any other connection error is raised unchanged",
            connect_error="IO Error: unauthorized",
            expected_error_type="FakeDuckDbError",
            expected_help=None,
            expected_message_fragment="IO Error: unauthorized",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_failing_motherduck_connect_when_connecting_then_unsupported_version_has_help(
    test_case: MotherDuckConnectErrorTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    adapter: MotherDuckAdapter = MotherDuckAdapter()
    _ = install_failing_fake_duckdb_module(monkeypatch, connect_error=test_case.connect_error)

    with pytest.raises(Exception) as raised:
        adapter.connect({"database": "md:analytics"})

    assert type(raised.value).__name__ == test_case.expected_error_type
    assert getattr(raised.value, "help", None) == test_case.expected_help
    assert test_case.expected_message_fragment in str(raised.value)


@pytest.mark.parametrize(
    "test_case",
    [
        MotherDuckAdapterDefaultsTestCase(
            description="returns MotherDuck adapter defaults",
            expected_default_schema="main",
            expected_sql_analysis_dialect="duckdb",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_motherduck_adapter_when_checking_defaults_then_returns_duckdb_defaults(
    test_case: MotherDuckAdapterDefaultsTestCase,
) -> None:
    adapter: MotherDuckAdapter = MotherDuckAdapter()

    assert adapter.default_schema() == test_case.expected_default_schema
    assert adapter.sql_analysis_dialect() == test_case.expected_sql_analysis_dialect


@pytest.mark.parametrize(
    "test_case",
    [
        MotherDuckPruneSqlTestCase(
            description="inherits DuckDB fingerprint pruning SQL",
            database=None,
            schema="analytics",
            retain_versions=5,
            expected_fragments=(
                "DELETE FROM analytics._sqlbuild_fingerprints WHERE rowid IN",
                "PARTITION BY node_type, node_name",
                "ORDER BY ts DESC, run_id DESC",
                "__sqlbuild_history_rank > 5",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_fingerprint_table_when_rendering_prune_then_motherduck_inherits_duckdb_pattern(
    test_case: MotherDuckPruneSqlTestCase,
) -> None:
    adapter: MotherDuckAdapter = MotherDuckAdapter()

    sql: str = adapter.render_prune_fingerprint_history_sql(
        database=test_case.database,
        schema=test_case.schema,
        retain_versions=test_case.retain_versions,
    )

    for fragment in test_case.expected_fragments:
        assert fragment in sql


@pytest.mark.parametrize(
    "test_case",
    [
        MotherDuckPruneSqlTestCase(
            description="inherits DuckDB source freshness pruning SQL",
            database=None,
            schema="analytics",
            retain_versions=3,
            expected_fragments=(
                "DELETE FROM analytics._sqlbuild_source_freshness WHERE rowid IN",
                "PARTITION BY source_name, target_database, target_schema, target_name",
                "ORDER BY observed_at DESC, run_id DESC",
                "__sqlbuild_history_rank > 3",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_source_freshness_table_when_rendering_prune_then_motherduck_inherits_duckdb_pattern(
    test_case: MotherDuckPruneSqlTestCase,
) -> None:
    adapter: MotherDuckAdapter = MotherDuckAdapter()

    sql: str = adapter.render_prune_source_freshness_history_sql(
        database=test_case.database,
        schema=test_case.schema,
        retain_versions=test_case.retain_versions,
    )

    for fragment in test_case.expected_fragments:
        assert fragment in sql
