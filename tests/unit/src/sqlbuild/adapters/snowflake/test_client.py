from __future__ import annotations

import json
import os
from collections.abc import Callable, Iterator
from datetime import UTC, datetime, timedelta, timezone
from pathlib import Path
from typing import Any, cast
from unittest.mock import patch

import pytest
from snowflake.connector.errors import ProgrammingError

from sqlbuild._native import FunctionArgument, FunctionReturnColumn, InferredNullability
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.exceptions import AdapterUserError
from sqlbuild.adapter.contract.models import (
    ColumnInfo,
    ExpressionInferenceProfile,
    QueryResult,
    RelationInfo,
    SchemaDiffResult,
    TableFreshnessMetadata,
    TableFreshnessRequest,
)
from sqlbuild.adapter.contract.types import (
    CursorKind,
    FunctionNullabilityRule,
    TableFreshnessStatus,
)
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from sqlbuild.compiler.compile.types import FunctionLanguage
from sqlbuild.runtime.query_tags.main.invocation_tags_scope import invocation_tags_scope
from sqlbuild.runtime.query_tags.main.user_query_tag_scope import user_query_tag_scope
from tests.unit.src.sqlbuild.adapters.snowflake._test_types import (
    SnowflakeConnectConfigTestCase,
    SnowflakeEnsureSchemaTestCase,
    SnowflakeExpiredLoginTestCase,
    SnowflakeExpressionInferenceProfileTestCase,
    SnowflakeInformationSchemaFilterTestCase,
    SnowflakeInvalidSecondaryRolesTestCase,
    SnowflakeLoadSeedTestCase,
    SnowflakeMergeExclusionTestCase,
    SnowflakeMergeStoredNamesTestCase,
    SnowflakeMoveOrCopyRelationTestCase,
    SnowflakePlatformDetectionTestCase,
    SnowflakePruneSqlTestCase,
    SnowflakePythonTableFunctionTestCase,
    SnowflakeQualifiedColumnInspectionTestCase,
    SnowflakeQueryColumnNamesTestCase,
    SnowflakeQueryColumnTypesTestCase,
    SnowflakeRelationAgeMetadataTestCase,
    SnowflakeRenderCloneTestCase,
    SnowflakeRenderCursorBoundLiteralTestCase,
    SnowflakeRenderIdentifierTestCase,
    SnowflakeRenderPythonFunctionTestCase,
    SnowflakeRenderTableFunctionTestCase,
    SnowflakeSchemaDiffTestCase,
    SnowflakeSchemaExistsTestCase,
    SnowflakeSeedReplaceTestCase,
    SnowflakeSessionQueryTagTestCase,
    SnowflakeTableFreshnessBatchTestCase,
    SnowflakeTableFreshnessMetadataErrorTestCase,
    SnowflakeTableFreshnessMetadataTestCase,
    SnowflakeTableFreshnessOutcomeTestCase,
    SnowflakeTableFunctionColumnsErrorTestCase,
    SnowflakeTableFunctionRunTestCase,
    SnowflakeTableTypeDdlTestCase,
    SnowflakeUntaggedStatementTestCase,
)
from tests.unit.src.sqlbuild.adapters.snowflake.helpers import (
    EXPIRES_AFTER_REACHING,
    EXPIRES_AFTER_RESENDING,
    EXPIRES_BEFORE_REACHING,
    FakeSnowflakeDescribeConnection,
    FakeSnowflakeDescribeCursor,
    FakeSnowflakeMetadataConnection,
    FakeSnowflakeMetadataCursor,
    FakeSnowflakeMetadataSequenceConnection,
    FakeSnowflakeMissingObjectCursor,
    FakeSnowflakeQueryCursor,
    FakeSnowflakeRawConnection,
    build_bulk_columns_rows,
    build_bulk_sequence_connection,
    build_qualified_column_relations,
    build_show_columns_rows,
    connect_expiring_login,
    describe_equivalent_numeric_relation,
    expected_qualified_columns,
    install_fake_snowflake_connector,
    pandas_order_totals_statement,
    run_python_table_function,
)

_RECORD_RESULT_SQL: str = "INSERT INTO _sqlbuild_node_results VALUES (1)"
_REOPENED_LOGIN_SQL: tuple[str, ...] = (
    "USE WAREHOUSE BUILD_WH",
    "USE DATABASE ANALYTICS",
    'USE ROLE "REPORTER"',
    'USE SCHEMA "ANALYTICS"."STAGING"',
    _RECORD_RESULT_SQL,
)
_FIRST_LOGIN_SQL: tuple[str, ...] = (
    "USE WAREHOUSE BUILD_WH",
    "USE DATABASE ANALYTICS",
    _RECORD_RESULT_SQL,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeTableTypeDdlTestCase(
            description="permanent CTAS omits transient keyword",
            table_type="permanent",
            expected_prefix="CREATE OR REPLACE TABLE analytics.orders AS",
        ),
        SnowflakeTableTypeDdlTestCase(
            description="transient CTAS includes transient keyword",
            table_type="transient",
            expected_prefix="CREATE OR REPLACE TRANSIENT TABLE analytics.orders AS",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_table_type_config_when_creating_table_as_then_renders_expected_kind(
    test_case: SnowflakeTableTypeDdlTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    recorder: StatementRecorder = StatementRecorder()

    with patch.object(adapter, "execute") as execute:
        adapter.create_table_as(
            connection=object(),
            destination="analytics.orders",
            sql="SELECT 1 AS id",
            config={"table_type": test_case.table_type},
            statement_recorder=recorder,
        )

    sql: str = str(execute.call_args.kwargs["sql"])
    assert sql.startswith(test_case.expected_prefix)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeTableTypeDdlTestCase(
            description="permanent initial snapshot omits transient keyword",
            table_type="permanent",
            expected_prefix="CREATE OR REPLACE TABLE analytics.orders AS",
        ),
        SnowflakeTableTypeDdlTestCase(
            description="transient initial snapshot includes transient keyword",
            table_type="transient",
            expected_prefix="CREATE OR REPLACE TRANSIENT TABLE analytics.orders AS",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_table_type_when_rendering_initial_snapshot_then_uses_expected_kind(
    test_case: SnowflakeTableTypeDdlTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    statements: tuple[str, ...] = adapter.render_create_initial_snapshot_destination(
        table_type=test_case.table_type,
        destination="analytics.orders",
        origin="analytics.orders__delta",
        snapshot_strategy="timestamp",
        updated_at_column="updated_at",
        observed_at_column=None,
        valid_from_column="valid_from",
        valid_to_column="valid_to",
        initial_valid_from=None,
    )

    assert statements[0].startswith(test_case.expected_prefix)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeExpressionInferenceProfileTestCase(
            description="returns Snowflake inference rules",
            expected_sql_analysis_dialect="snowflake",
            expected_identifier_limit=255,
            expected_rule_results={
                "IFF": InferredNullability.NON_NULL,
                "UPPER": InferredNullability.NON_NULL,
            },
            expected_return_types={
                "DATE_FROM_PARTS": "DATE",
                "LISTAGG": "TEXT",
                "LIST_AGG": "TEXT",
                "OBJECT_AGG": "OBJECT",
                "STRING_AGG": "TEXT",
                "TO_JSON": "TEXT",
                "TO_TIMESTAMP": "TIMESTAMP",
                "TRY_TO_DATE": "DATE",
                "TRY_TO_DOUBLE": "FLOAT",
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_adapter_when_getting_inference_profile_then_returns_expected_rules(
    test_case: SnowflakeExpressionInferenceProfileTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    profile: ExpressionInferenceProfile = adapter.expression_inference_profile()

    assert profile.sql_analysis_dialect == test_case.expected_sql_analysis_dialect
    assert adapter.maximum_identifier_length() == test_case.expected_identifier_limit
    iff_rule: FunctionNullabilityRule | None = profile.function_nullability_rule("IFF")
    upper_rule: FunctionNullabilityRule | None = profile.function_nullability_rule("UPPER")
    assert iff_rule is not None
    assert upper_rule is not None
    assert (
        iff_rule(
            (
                InferredNullability.UNKNOWN,
                InferredNullability.NON_NULL,
                InferredNullability.NON_NULL,
            )
        )
        == test_case.expected_rule_results["IFF"]
    )
    assert upper_rule((InferredNullability.NON_NULL,)) == test_case.expected_rule_results["UPPER"]
    assert {
        function_name: profile.function_return_type(function_name)
        for function_name in test_case.expected_return_types
    } == test_case.expected_return_types


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeConnectConfigTestCase(
            description="defaults MFA token cache flags for username password MFA",
            config={
                "account": "acct",
                "user": "analytics",
                "password": "secret",
                "authenticator": "username_password_mfa",
            },
            expected_connect_kwargs={
                "account": "acct",
                "client_session_keep_alive": True,
                "user": "analytics",
                "password": "secret",
                "authenticator": "username_password_mfa",
                "client_request_mfa_token": True,
                "client_store_temporary_credential": True,
            },
        ),
        SnowflakeConnectConfigTestCase(
            description="preserves explicit MFA token cache flags",
            config={
                "account": "acct",
                "authenticator": "username_password_mfa",
                "client_request_mfa_token": False,
                "client_store_temporary_credential": False,
            },
            expected_connect_kwargs={
                "account": "acct",
                "client_session_keep_alive": True,
                "authenticator": "username_password_mfa",
                "client_request_mfa_token": False,
                "client_store_temporary_credential": False,
            },
        ),
        SnowflakeConnectConfigTestCase(
            description="defaults OAuth authorization code token caching",
            config={
                "account": "acct",
                "user": "analytics",
                "authenticator": "OAUTH_AUTHORIZATION_CODE",
            },
            expected_connect_kwargs={
                "account": "acct",
                "client_session_keep_alive": True,
                "user": "analytics",
                "authenticator": "OAUTH_AUTHORIZATION_CODE",
                "client_store_temporary_credential": True,
                "oauth_enable_refresh_tokens": True,
            },
        ),
        SnowflakeConnectConfigTestCase(
            description="preserves explicit OAuth authorization code cache flags",
            config={
                "account": "acct",
                "authenticator": "OAUTH_AUTHORIZATION_CODE",
                "client_store_temporary_credential": False,
                "oauth_enable_refresh_tokens": False,
            },
            expected_connect_kwargs={
                "account": "acct",
                "client_session_keep_alive": True,
                "authenticator": "OAUTH_AUTHORIZATION_CODE",
                "client_store_temporary_credential": False,
                "oauth_enable_refresh_tokens": False,
            },
        ),
        SnowflakeConnectConfigTestCase(
            description="keeps the login alive unless the project turns it off",
            config={
                "account": "acct",
                "authenticator": "programmatic_access_token",
                "token": "secret-token",
                "client_session_keep_alive": False,
            },
            expected_connect_kwargs={
                "account": "acct",
                "client_session_keep_alive": False,
                "authenticator": "programmatic_access_token",
                "token": "secret-token",
            },
        ),
        SnowflakeConnectConfigTestCase(
            description="keeps a keep-alive opt-out set through session parameters",
            config={
                "account": "acct",
                "authenticator": "programmatic_access_token",
                "token": "secret-token",
                "session_parameters": {"client_session_keep_alive": False},
            },
            expected_connect_kwargs={
                "account": "acct",
                "authenticator": "programmatic_access_token",
                "token": "secret-token",
                "session_parameters": {"client_session_keep_alive": False},
            },
        ),
        SnowflakeConnectConfigTestCase(
            description="strips SQLBuild routing keys and SQLLoad's load_method before connector call",
            config={
                "source": "explicit",
                "profile": "analytics",
                "target": "dev",
                "project_dir": "dbt_project",
                "profiles_dir": "profiles",
                "load_method": {"type": "external_stage", "url": "s3://lake/", "name": "DB.RAW.S"},
                "account": "acct",
                "authenticator": "programmatic_access_token",
                "token": "secret-token",
            },
            expected_connect_kwargs={
                "account": "acct",
                "client_session_keep_alive": True,
                "authenticator": "programmatic_access_token",
                "token": "secret-token",
            },
        ),
        SnowflakeConnectConfigTestCase(
            description="allows explicit secondary roles",
            config={
                "account": "acct",
                "authenticator": "programmatic_access_token",
                "token": "secret-token",
                "secondary_roles": "ALL",
            },
            expected_connect_kwargs={
                "account": "acct",
                "client_session_keep_alive": True,
                "authenticator": "programmatic_access_token",
                "token": "secret-token",
            },
            expected_session_statements=("USE SECONDARY ROLES ALL",),
        ),
        SnowflakeConnectConfigTestCase(
            description="a key pair's text passphrase reaches the connector as the bytes it takes",
            config={
                "account": "acct",
                "user": "loader",
                "private_key_file": "rsa_key.p8",
                "private_key_passphrase": "pässphrase",
            },
            expected_connect_kwargs={
                "account": "acct",
                "client_session_keep_alive": True,
                "user": "loader",
                "private_key_file": "rsa_key.p8",
                "private_key_passphrase": "pässphrase".encode(),
            },
            expected_session_statements=(),
        ),
        SnowflakeConnectConfigTestCase(
            description="programmatic token selects role during authentication without switching it",
            config={
                "account": "acct",
                "authenticator": "programmatic_access_token",
                "token": "secret-token",
                "role": "DEVELOPER",
                "warehouse": "DEV_WH",
                "database": "ANALYTICS",
            },
            expected_connect_kwargs={
                "account": "acct",
                "client_session_keep_alive": True,
                "authenticator": "programmatic_access_token",
                "token": "secret-token",
                "role": "DEVELOPER",
                "warehouse": "DEV_WH",
                "database": "ANALYTICS",
            },
            expected_session_statements=(
                "USE WAREHOUSE DEV_WH",
                "USE DATABASE ANALYTICS",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_connection_config_when_connecting_then_uses_expected_connector_and_session_config(
    test_case: SnowflakeConnectConfigTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    captured_kwargs: dict[str, object]
    raw_connection: FakeSnowflakeRawConnection
    captured_kwargs, raw_connection = install_fake_snowflake_connector(monkeypatch)
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    adapter.connect(test_case.config)

    assert captured_kwargs == test_case.expected_connect_kwargs
    assert tuple(raw_connection.executed_sql) == test_case.expected_session_statements


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakePlatformDetectionTestCase(
            description="connector platform detection is turned off when the user has not chosen",
            environment={},
            expected_value="true",
        ),
        SnowflakePlatformDetectionTestCase(
            description="the user's own platform detection setting is kept",
            environment={"SNOWFLAKE_DISABLE_PLATFORM_DETECTION": "false"},
            expected_value="false",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_platform_detection_setting_when_connecting_then_user_choice_wins(
    test_case: SnowflakePlatformDetectionTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    environment: dict[str, str] = dict(test_case.environment)
    monkeypatch.setattr(os, "environ", environment)
    _ = install_fake_snowflake_connector(monkeypatch)

    SnowflakeAdapter().connect({"account": "acct"})

    assert environment["SNOWFLAKE_DISABLE_PLATFORM_DETECTION"] == test_case.expected_value


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeExpiredLoginTestCase(
            description="a key-pair login that expired before the statement reached Snowflake "
            "logs in again, restores the session's place and runs the statement once more",
            extra_config={},
            earlier_statements=(),
            statement=_RECORD_RESULT_SQL,
            expiries=(EXPIRES_BEFORE_REACHING,),
            expected_logins=2,
            expected_last_login_sql=_REOPENED_LOGIN_SQL,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_unattended_login_expired_before_the_statement_when_executing_then_reopens_and_runs_it(
    test_case: SnowflakeExpiredLoginTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    service, adapter, connection = connect_expiring_login(
        monkeypatch,
        expiring_statement=test_case.statement,
        expiries=test_case.expiries,
        extra_config=test_case.extra_config,
        earlier_statements=test_case.earlier_statements,
    )

    adapter.execute(connection=connection, sql=test_case.statement)

    assert len(service.logins) == test_case.expected_logins
    assert tuple(service.logins[-1].executed_sql) == test_case.expected_last_login_sql
    assert service.logins[0].closed
    assert service.connect_kwargs[-1] == service.connect_kwargs[0]


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeExpiredLoginTestCase(
            description="a login that expires again after logging in again fails the statement",
            extra_config={},
            earlier_statements=(),
            statement=_RECORD_RESULT_SQL,
            expiries=(EXPIRES_BEFORE_REACHING, EXPIRES_BEFORE_REACHING),
            expected_logins=2,
            expected_last_login_sql=_REOPENED_LOGIN_SQL,
        ),
        SnowflakeExpiredLoginTestCase(
            description="a browser login needs a person to sign in again, so it is not reopened",
            extra_config={"authenticator": "externalbrowser"},
            earlier_statements=(),
            statement=_RECORD_RESULT_SQL,
            expiries=(EXPIRES_BEFORE_REACHING,),
            expected_logins=1,
            expected_last_login_sql=_FIRST_LOGIN_SQL,
        ),
        SnowflakeExpiredLoginTestCase(
            description="a statement Snowflake already took may have run, so it is not run again",
            extra_config={},
            earlier_statements=(),
            statement=_RECORD_RESULT_SQL,
            expiries=(EXPIRES_AFTER_REACHING,),
            expected_logins=1,
            expected_last_login_sql=_FIRST_LOGIN_SQL,
        ),
        SnowflakeExpiredLoginTestCase(
            description="a statement the connector sent twice may have reached Snowflake, "
            "so it is not run again",
            extra_config={},
            earlier_statements=(),
            statement=_RECORD_RESULT_SQL,
            expiries=(EXPIRES_AFTER_RESENDING,),
            expected_logins=1,
            expected_last_login_sql=_FIRST_LOGIN_SQL,
        ),
        SnowflakeExpiredLoginTestCase(
            description="a statement inside an open transaction is not moved to a new login",
            extra_config={},
            earlier_statements=("BEGIN",),
            statement=_RECORD_RESULT_SQL,
            expiries=(EXPIRES_BEFORE_REACHING,),
            expected_logins=1,
            expected_last_login_sql=(*_FIRST_LOGIN_SQL[:2], "BEGIN", _RECORD_RESULT_SQL),
        ),
        SnowflakeExpiredLoginTestCase(
            description="a COMMIT is not run on a new login, which has nothing to commit",
            extra_config={},
            earlier_statements=("BEGIN", _RECORD_RESULT_SQL),
            statement="COMMIT",
            expiries=(EXPIRES_BEFORE_REACHING,),
            expected_logins=1,
            expected_last_login_sql=(
                *_FIRST_LOGIN_SQL[:2],
                "BEGIN",
                _RECORD_RESULT_SQL,
                "COMMIT",
            ),
        ),
        SnowflakeExpiredLoginTestCase(
            description="a session setting a new login wouldn't have keeps the statement on its "
            "login",
            extra_config={},
            earlier_statements=("ALTER SESSION SET TIMEZONE = 'UTC'",),
            statement=_RECORD_RESULT_SQL,
            expiries=(EXPIRES_BEFORE_REACHING,),
            expected_logins=1,
            expected_last_login_sql=(
                *_FIRST_LOGIN_SQL[:2],
                "ALTER SESSION SET TIMEZONE = 'UTC'",
                _RECORD_RESULT_SQL,
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_expired_login_that_cannot_be_reopened_safely_when_executing_then_fails(
    test_case: SnowflakeExpiredLoginTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    service, adapter, connection = connect_expiring_login(
        monkeypatch,
        expiring_statement=test_case.statement,
        expiries=test_case.expiries,
        extra_config=test_case.extra_config,
        earlier_statements=test_case.earlier_statements,
    )

    with pytest.raises(ProgrammingError, match="expired"):
        adapter.execute(connection=connection, sql=test_case.statement)

    assert len(service.logins) == test_case.expected_logins
    assert tuple(service.logins[-1].executed_sql) == test_case.expected_last_login_sql


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeInvalidSecondaryRolesTestCase(
            description="named role is not a supported secondary-role mode",
            secondary_roles="TRANSFORMER",
            expected_error="secondary_roles must be 'ALL' or 'NONE'",
        )
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_secondary_roles_when_connecting_then_fails_before_opening_connection(
    test_case: SnowflakeInvalidSecondaryRolesTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    captured_kwargs, _ = install_fake_snowflake_connector(monkeypatch)
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    with pytest.raises(AdapterUserError, match=test_case.expected_error):
        adapter.connect({"account": "acct", "secondary_roles": test_case.secondary_roles})

    assert captured_kwargs == {}


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeInformationSchemaFilterTestCase(
            description="uppercases relation schema filter bind values",
            database="ANALYTICS",
            schemas=("staging",),
            names=("commerce__stg_order",),
            expected_params=("STAGING", "COMMERCE__STG_ORDER", "ANALYTICS"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_lowercase_schema_when_listing_relations_then_uppercases_filter_bind_values(
    test_case: SnowflakeInformationSchemaFilterTestCase,
) -> None:
    cursor: FakeSnowflakeMetadataCursor = FakeSnowflakeMetadataCursor(
        rows=[
            (
                "COMMERCE__STG_ORDER",
                "STAGING",
                "BASE TABLE",
                "YES",
                datetime(2026, 8, 1, tzinfo=UTC),
                datetime(2026, 8, 2, tzinfo=UTC),
                1,
            )
        ]
    )
    connection: FakeSnowflakeMetadataConnection = FakeSnowflakeMetadataConnection(cursor)
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    relations: tuple[Any, ...] = adapter.list_relations(
        connection=cast(Any, connection),
        database=test_case.database,
        schemas=test_case.schemas,
        names=test_case.names,
    )

    assert cursor.executed_params == test_case.expected_params
    assert cursor.executed_sql is not None
    assert "UPPER(table_" not in cursor.executed_sql
    assert len(relations) == 1
    assert relations[0].schema == "staging"
    assert relations[0].name == "commerce__stg_order"
    assert relations[0].retention_days == 1
    assert relations[0].is_transient is True
    assert relations[0].created_at == datetime(2026, 8, 1, tzinfo=UTC)
    assert relations[0].last_altered_at == datetime(2026, 8, 2, tzinfo=UTC)
    assert "created, last_altered" in str(cursor.executed_sql)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeInformationSchemaFilterTestCase(
            description="uppercases column schema filter bind values",
            database="ANALYTICS",
            schemas=("staging",),
            names=("commerce__stg_order",),
            expected_params=("STAGING", "COMMERCE__STG_ORDER", "ANALYTICS"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_lowercase_schema_when_getting_all_columns_then_uppercases_filter_bind_values(
    test_case: SnowflakeInformationSchemaFilterTestCase,
) -> None:
    cursor: FakeSnowflakeMetadataCursor = FakeSnowflakeMetadataCursor(
        rows=[("COMMERCE__STG_ORDER", "ID", "NUMBER", 38, 0, None)]
    )
    connection: FakeSnowflakeMetadataConnection = FakeSnowflakeMetadataConnection(cursor)
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    columns: dict[str, tuple[ColumnInfo, ...]] = adapter.get_all_columns(
        connection=cast(Any, connection),
        database=test_case.database,
        schemas=test_case.schemas,
        names=test_case.names,
    )

    assert cursor.executed_params == test_case.expected_params
    assert cursor.executed_sql is not None
    assert "UPPER(table_" not in cursor.executed_sql
    assert tuple(columns) == ("commerce__stg_order",)
    assert columns["commerce__stg_order"][0].name == "id"


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeQualifiedColumnInspectionTestCase(
            description="32 mixed relations use exact SHOW and match bulk normalization",
            relation_count=32,
            expected_statement_count=32,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_32_mixed_relations_when_getting_columns_then_exact_and_bulk_are_equivalent(
    test_case: SnowflakeQualifiedColumnInspectionTestCase,
) -> None:
    relations: tuple[RelationInfo, ...] = build_qualified_column_relations(
        count=test_case.relation_count
    )
    ordered_relations: tuple[RelationInfo, ...] = tuple(
        sorted(relations, key=lambda relation: tuple(part or "" for part in relation.identity))
    )
    exact_connection: FakeSnowflakeMetadataSequenceConnection = (
        FakeSnowflakeMetadataSequenceConnection(
            tuple(
                FakeSnowflakeMetadataCursor(rows=build_show_columns_rows(relation=relation))
                for relation in ordered_relations
            )
        )
    )
    bulk_cursor: FakeSnowflakeMetadataCursor = FakeSnowflakeMetadataCursor(
        rows=build_bulk_columns_rows(relations=relations)
    )
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    exact_columns: dict[tuple[str | None, str | None, str], tuple[ColumnInfo, ...]] = (
        adapter.get_columns_for_relations(
            connection=cast(Any, exact_connection), relations=relations
        )
    )
    bulk_columns: dict[tuple[str | None, str | None, str], tuple[ColumnInfo, ...]] = (
        adapter._get_columns_for_relations_bulk(
            connection=cast(Any, FakeSnowflakeMetadataConnection(bulk_cursor)),
            relations=relations,
        )
    )

    executed_sql: tuple[str, ...] = tuple(
        cursor.executed_sql or "" for cursor in exact_connection.returned_cursors
    )
    assert len(executed_sql) == test_case.expected_statement_count
    assert any("SHOW COLUMNS IN TABLE" in sql for sql in executed_sql)
    assert any("SHOW COLUMNS IN VIEW" in sql for sql in executed_sql)
    assert exact_columns == expected_qualified_columns(relations=relations)
    assert bulk_columns == exact_columns
    assert ("analytics", "schema_a", "shared") in exact_columns
    assert ("analytics", "schema_b", "shared") in exact_columns


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeQualifiedColumnInspectionTestCase(
            description="33 mixed relations use one database-qualified bulk query",
            relation_count=33,
            expected_statement_count=1,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_33_mixed_relations_when_getting_columns_then_uses_bulk_query(
    test_case: SnowflakeQualifiedColumnInspectionTestCase,
) -> None:
    relations: tuple[RelationInfo, ...] = build_qualified_column_relations(
        count=test_case.relation_count
    )
    cursor: FakeSnowflakeMetadataCursor = FakeSnowflakeMetadataCursor(
        rows=build_bulk_columns_rows(relations=relations)
    )
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    columns: dict[tuple[str | None, str | None, str], tuple[ColumnInfo, ...]] = (
        adapter.get_columns_for_relations(
            connection=cast(Any, FakeSnowflakeMetadataConnection(cursor)), relations=relations
        )
    )

    assert cursor.executed_sql is not None
    assert test_case.expected_statement_count == 1
    assert 'FROM "ANALYTICS".information_schema.columns' in cursor.executed_sql
    assert "table_schema = %s AND table_name IN" in cursor.executed_sql
    assert columns == expected_qualified_columns(relations=relations)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeQualifiedColumnInspectionTestCase(
            description="251 relations use one bounded bulk query and merge all results",
            relation_count=251,
            expected_statement_count=1,
        ),
        SnowflakeQualifiedColumnInspectionTestCase(
            description="1000 relations use one bounded bulk query and merge all results",
            relation_count=1000,
            expected_statement_count=1,
        ),
        SnowflakeQualifiedColumnInspectionTestCase(
            description="2001 relations use two bounded bulk queries and merge all results",
            relation_count=2001,
            expected_statement_count=2,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_large_relation_set_when_getting_columns_then_chunks_and_merges_bulk_results(
    test_case: SnowflakeQualifiedColumnInspectionTestCase,
) -> None:
    relations: tuple[RelationInfo, ...] = build_qualified_column_relations(
        count=test_case.relation_count
    )
    ordered_relations: tuple[RelationInfo, ...] = tuple(
        sorted(relations, key=lambda relation: tuple(part or "" for part in relation.identity))
    )
    connection: FakeSnowflakeMetadataSequenceConnection = build_bulk_sequence_connection(
        relations=ordered_relations, chunk_size=2000
    )

    columns: dict[tuple[str | None, str | None, str], tuple[ColumnInfo, ...]] = (
        SnowflakeAdapter().get_columns_for_relations(
            connection=cast(Any, connection), relations=relations
        )
    )

    assert len(connection.returned_cursors) == test_case.expected_statement_count
    assert columns == expected_qualified_columns(relations=relations)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakePruneSqlTestCase(
            description="renders fingerprint pruning with delete using ranked stale rows",
            database=None,
            schema="ANALYTICS",
            retain_versions=5,
            expected_fragments=(
                "DELETE FROM ANALYTICS._sqlbuild_fingerprints AS target USING",
                "ROW_NUMBER() OVER",
                "PARTITION BY node_type, node_name",
                "ORDER BY ts DESC, run_id DESC",
                "__sqlbuild_history_rank > 5",
                "target.node_type = stale.node_type",
                "target.node_name = stale.node_name",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_fingerprint_table_when_rendering_prune_then_snowflake_uses_history_rank(
    test_case: SnowflakePruneSqlTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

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
        SnowflakePruneSqlTestCase(
            description="renders source freshness pruning with null-safe full identity",
            database=None,
            schema="ANALYTICS",
            retain_versions=3,
            expected_fragments=(
                "DELETE FROM ANALYTICS._sqlbuild_source_freshness AS target USING",
                "ROW_NUMBER() OVER",
                "PARTITION BY source_name, target_database, target_schema, target_name",
                "ORDER BY observed_at DESC, run_id DESC",
                "__sqlbuild_history_rank > 3",
                "EQUAL_NULL(target.target_database, stale.target_database)",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_source_freshness_table_when_rendering_prune_then_snowflake_uses_history_rank(
    test_case: SnowflakePruneSqlTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    sql: str = adapter.render_prune_source_freshness_history_sql(
        database=test_case.database,
        schema=test_case.schema,
        retain_versions=test_case.retain_versions,
    )

    for fragment in test_case.expected_fragments:
        assert fragment in sql


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRenderCursorBoundLiteralTestCase(
            description="renders naive timestamp cursor bounds as TIMESTAMP_NTZ, which DATE columns compare at midnight",
            value="2024-01-15T00:00:01",
            cursor_type=CursorKind.TIMESTAMP,
            expected_literal="TO_TIMESTAMP_NTZ('2024-01-15T00:00:01')",
        ),
        SnowflakeRenderCursorBoundLiteralTestCase(
            description="renders date-only timestamp cursor bounds as TIMESTAMP_NTZ",
            value="2024-01-15",
            cursor_type=CursorKind.TIMESTAMP,
            expected_literal="TO_TIMESTAMP_NTZ('2024-01-15')",
        ),
        SnowflakeRenderCursorBoundLiteralTestCase(
            description="renders UTC timestamp cursor bounds for column-directed coercion",
            value="2026-09-14 00:00:00.000Z",
            cursor_type=CursorKind.TIMESTAMP,
            expected_literal="'2026-09-14 00:00:00.000Z'",
        ),
        SnowflakeRenderCursorBoundLiteralTestCase(
            description="renders nonzero offset cursor bounds for column-directed coercion",
            value="2026-09-14T08:00:00+08:00",
            cursor_type=CursorKind.TIMESTAMP,
            expected_literal="'2026-09-14T08:00:00+08:00'",
        ),
        SnowflakeRenderCursorBoundLiteralTestCase(
            description="renders integer cursor bounds without quotes",
            value="42",
            cursor_type=CursorKind.INTEGER,
            expected_literal="42",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_cursor_bounds_when_rendering_then_snowflake_returns_expected_literal(
    test_case: SnowflakeRenderCursorBoundLiteralTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    result: str = adapter.render_cursor_bound_literal(
        value=test_case.value, cursor_type=test_case.cursor_type
    )

    assert result == test_case.expected_literal


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRenderCloneTestCase(
            description="renders zero copy table clone by default",
            source="prod.fact_orders",
            target="dev.fact_orders",
            hard_copy=False,
            origin_is_transient=False,
            expected_statements=("CREATE OR REPLACE TABLE dev.fact_orders CLONE prod.fact_orders",),
            expected_supports_zero_copy=True,
        ),
        SnowflakeRenderCloneTestCase(
            description="renders transient clone when origin is transient",
            source="prod.fact_orders",
            target="dev.fact_orders",
            hard_copy=False,
            origin_is_transient=True,
            expected_statements=(
                "CREATE OR REPLACE TRANSIENT TABLE dev.fact_orders CLONE prod.fact_orders",
            ),
            expected_supports_zero_copy=True,
        ),
        SnowflakeRenderCloneTestCase(
            description="renders transient CTAS when hard copy is requested",
            source="prod.fact_orders",
            target="dev.fact_orders",
            hard_copy=True,
            origin_is_transient=False,
            expected_statements=(
                "CREATE OR REPLACE TRANSIENT TABLE dev.fact_orders AS SELECT * FROM prod.fact_orders",
            ),
            expected_supports_zero_copy=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_clone_request_when_rendering_then_snowflake_uses_expected_clone_sql(
    test_case: SnowflakeRenderCloneTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    statements: tuple[str, ...] = adapter.render_clone(
        origin=test_case.source,
        destination=test_case.target,
        hard_copy=test_case.hard_copy,
        origin_is_transient=test_case.origin_is_transient,
    )

    assert adapter.supports_zero_copy_clone() is test_case.expected_supports_zero_copy
    assert statements == test_case.expected_statements


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeMoveOrCopyRelationTestCase(
            description="moves table across schemas with native rename",
            source="ANALYTICS.MARTS.FACT_ORDERS",
            target="ANALYTICS.MARTS__SQB_PHYSICAL.FACT_ORDERS__V_ABC123",
            expected_statements=(
                "ALTER TABLE ANALYTICS.MARTS.FACT_ORDERS "
                "RENAME TO ANALYTICS.MARTS__SQB_PHYSICAL.FACT_ORDERS__V_ABC123",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_cross_schema_table_move_when_moving_then_snowflake_uses_native_rename(
    test_case: SnowflakeMoveOrCopyRelationTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    cursor: FakeSnowflakeDescribeCursor = FakeSnowflakeDescribeCursor(())
    connection: FakeSnowflakeDescribeConnection = FakeSnowflakeDescribeConnection(cursor)
    statement_recorder: StatementRecorder = StatementRecorder()

    adapter.move_or_copy_relation(
        connection=connection,
        origin=test_case.source,
        destination=test_case.target,
        remove_origin=True,
        allow_copy_fallback=False,
        statement_recorder=statement_recorder,
    )

    assert tuple(connection.executed_sql) == test_case.expected_statements
    assert tuple(event.content for event in statement_recorder.snapshot()) == (
        test_case.expected_statements
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRenderIdentifierTestCase(
            description="uppercases logical lowercase identifiers before quoting",
            name="event_id",
            expected_identifier='"EVENT_ID"',
        ),
        SnowflakeRenderIdentifierTestCase(
            description="escapes quotes after applying Snowflake uppercase semantics",
            name='event"id',
            expected_identifier='"EVENT""ID"',
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_identifier_when_rendering_then_snowflake_quotes_uppercase_identifier(
    test_case: SnowflakeRenderIdentifierTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    identifier: str = adapter.render_identifier(test_case.name)

    assert identifier == test_case.expected_identifier


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRenderIdentifierTestCase(
            description="preserves explicitly quoted mixed-case identifier",
            name="Order_ID",
            expected_identifier='"Order_ID"',
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_exact_identifier_when_rendering_then_snowflake_preserves_case(
    test_case: SnowflakeRenderIdentifierTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    identifier: str = adapter.render_exact_identifier(test_case.name)

    assert identifier == test_case.expected_identifier


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeMergeExclusionTestCase(
            description="snowflake selective merge",
            expected_update_assignment='"STATUS" = __source."STATUS"',
            expected_insert_clause=(
                ' ("TENANT_ID", "ORDER_ID", "STATUS", "UPDATED_AT") VALUES '
                '(__source."TENANT_ID", __source."ORDER_ID", __source."STATUS", '
                '__source."UPDATED_AT")'
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_composite_key_and_case_different_exclusion_when_rendering_merge_then_updates_only_mutable_columns(  # noqa: E501
    test_case: SnowflakeMergeExclusionTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    rendered_sql: str = adapter.render_merge(
        destination="ANALYTICS.ORDERS",
        sql="SELECT tenant_id, order_id, status, updated_at FROM DELTA_ORDERS",
        unique_key=("tenant_id", "order_id"),
        source_columns=("tenant_id", "order_id", "status", "updated_at"),
        exclude_columns=("UPDATED_AT",),
    )[0]
    update_clause, insert_clause = rendered_sql.split("WHEN NOT MATCHED THEN INSERT", maxsplit=1)
    update_assignments: str = update_clause.split("WHEN MATCHED THEN UPDATE SET", maxsplit=1)[1]

    assert '"TENANT_ID" = __source."TENANT_ID"' not in update_assignments
    assert '"ORDER_ID" = __source."ORDER_ID"' not in update_assignments
    assert '"UPDATED_AT" = __source."UPDATED_AT"' not in update_assignments
    assert test_case.expected_update_assignment in update_assignments
    assert insert_clause == test_case.expected_insert_clause


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeMergeStoredNamesTestCase(
            description="lower-case and mixed-case stored names keep their spelling",
            stored_names=("ORDER_ID", "country code", "orderTotal"),
            expected_update_assignments=(
                '"country code" = __source."country code", "orderTotal" = __source."orderTotal"'
            ),
            expected_insert_clause=(
                ' ("ORDER_ID", "country code", "orderTotal") VALUES '
                '(__source."ORDER_ID", __source."country code", __source."orderTotal")'
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_stored_column_names_when_merging_then_snowflake_writes_each_as_stored(
    test_case: SnowflakeMergeStoredNamesTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    cursor: FakeSnowflakeDescribeCursor = FakeSnowflakeDescribeCursor(
        tuple((name,) for name in test_case.stored_names)
    )
    connection: FakeSnowflakeDescribeConnection = FakeSnowflakeDescribeConnection(cursor)

    adapter.merge(
        connection=connection,
        destination="ANALYTICS.ORDERS",
        sql="SELECT * FROM ANALYTICS.ORDERS__DELTA",
        unique_key=("order_id",),
        statement_recorder=StatementRecorder(),
    )
    update_clause, insert_clause = connection.executed_sql[-1].split(
        "WHEN NOT MATCHED THEN INSERT", maxsplit=1
    )

    assert update_clause.split("WHEN MATCHED THEN UPDATE SET ", maxsplit=1)[1].rstrip() == (
        test_case.expected_update_assignments
    )
    assert insert_clause == test_case.expected_insert_clause


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeTableFreshnessMetadataTestCase(
            description="returns last altered for physical table",
            row=("BASE TABLE", datetime(2026, 1, 2, 3, 4, 5)),
            expected_data_version=datetime(2026, 1, 2, 3, 4, 5),
            expected_value_kind="timestamp",
            expected_supports_metadata=True,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_physical_table_when_getting_freshness_metadata_then_returns_last_altered(
    test_case: SnowflakeTableFreshnessMetadataTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    cursor: FakeSnowflakeMetadataCursor = FakeSnowflakeMetadataCursor(test_case.row)
    connection: FakeSnowflakeMetadataConnection = FakeSnowflakeMetadataConnection(cursor)

    metadata: TableFreshnessMetadata = adapter.get_table_freshness_metadata(
        connection=connection,
        database="ANALYTICS",
        schema="RAW",
        name="ORDERS",
    )

    assert adapter.supports_table_freshness_metadata() is test_case.expected_supports_metadata
    assert metadata.data_version == test_case.expected_data_version
    assert metadata.value_kind == test_case.expected_value_kind
    assert metadata.observed_at == test_case.expected_data_version
    assert cursor.executed_sql is not None
    assert "UPPER(table_" not in cursor.executed_sql
    assert "information_schema.tables" in cursor.executed_sql
    assert "last_altered" in cursor.executed_sql
    assert cursor.executed_params == ("ORDERS", "RAW", "ANALYTICS")
    assert cursor.closed is True


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeTableFreshnessBatchTestCase(
            description="returns last altered for multiple physical tables",
            expected_data_versions=(
                datetime(2026, 1, 2, 3, 4, 5),
                datetime(2026, 1, 3, 4, 5, 6),
            ),
            expected_query_fragments=(
                "SELECT table_catalog, table_schema, table_name, table_type, last_altered",
                "table_catalog = %s",
                "table_schema = %s",
                "table_name IN (%s, %s)",
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_physical_tables_when_getting_freshness_metadata_then_batches_last_altered(
    test_case: SnowflakeTableFreshnessBatchTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    requests: tuple[TableFreshnessRequest, ...] = (
        TableFreshnessRequest(database="ANALYTICS", schema="RAW", name="ORDERS"),
        TableFreshnessRequest(database="ANALYTICS", schema="RAW", name="CUSTOMERS"),
    )
    cursor: FakeSnowflakeMetadataCursor = FakeSnowflakeMetadataCursor(
        rows=[
            ("ANALYTICS", "RAW", "ORDERS", "BASE TABLE", test_case.expected_data_versions[0]),
            ("ANALYTICS", "RAW", "CUSTOMERS", "BASE TABLE", test_case.expected_data_versions[1]),
        ]
    )
    connection: FakeSnowflakeMetadataConnection = FakeSnowflakeMetadataConnection(cursor)

    metadata_by_request: dict[TableFreshnessRequest, TableFreshnessMetadata] = (
        adapter.get_tables_freshness_metadata(connection=connection, requests=requests)
    )

    assert (
        tuple(metadata_by_request[request].data_version for request in requests)
        == test_case.expected_data_versions
    )
    assert all(metadata.value_kind == "timestamp" for metadata in metadata_by_request.values())
    assert cursor.executed_sql is not None
    for fragment in test_case.expected_query_fragments:
        assert fragment in cursor.executed_sql
    assert "UPPER(table_" not in cursor.executed_sql
    assert " OR " not in cursor.executed_sql
    assert cursor.executed_params == ("ANALYTICS", "RAW", "ORDERS", "CUSTOMERS")
    assert cursor.closed is True


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeTableFreshnessOutcomeTestCase(
            description="isolates absent, view, and null metadata per table",
            rows=(
                ("ANALYTICS", "RAW", "ORDERS", "BASE TABLE", datetime(2026, 1, 2, 3, 4, 5)),
                ("ANALYTICS", "RAW", "CUSTOMERS_V", "VIEW", datetime(2026, 1, 2, 3, 4, 5)),
                ("ANALYTICS", "RAW", "PAYMENTS", "BASE TABLE", None),
            ),
            expected_statuses={
                "ORDERS": TableFreshnessStatus.OBSERVED,
                "CUSTOMERS_V": TableFreshnessStatus.UNAVAILABLE,
                "PAYMENTS": TableFreshnessStatus.UNAVAILABLE,
                "SHIPMENTS": TableFreshnessStatus.UNAVAILABLE,
            },
            expected_message_fragments={
                "CUSTOMERS_V": "only supports physical tables",
                "PAYMENTS": "missing LAST_ALTERED",
                "SHIPMENTS": "not found for SHIPMENTS",
            },
        )
    ],
    ids=lambda case: case.description,
)
def test_given_batch_with_missing_and_unusable_tables_when_getting_freshness_then_reports_each_table(
    test_case: SnowflakeTableFreshnessOutcomeTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    requests: tuple[TableFreshnessRequest, ...] = tuple(
        TableFreshnessRequest(database="ANALYTICS", schema="RAW", name=name)
        for name in test_case.expected_statuses
    )
    cursor: FakeSnowflakeMetadataCursor = FakeSnowflakeMetadataCursor(rows=list(test_case.rows))
    connection: FakeSnowflakeMetadataConnection = FakeSnowflakeMetadataConnection(cursor)

    metadata_by_request: dict[TableFreshnessRequest, TableFreshnessMetadata] = (
        adapter.get_tables_freshness_metadata(connection=connection, requests=requests)
    )

    assert {
        request.name: metadata_by_request[request].status for request in requests
    } == test_case.expected_statuses
    assert metadata_by_request[requests[0]].data_version == test_case.rows[0][4]
    messages_by_name: dict[str, str] = {
        request.name: str(metadata.message) for request, metadata in metadata_by_request.items()
    }
    assert {
        name: fragment in messages_by_name[name]
        for name, fragment in test_case.expected_message_fragments.items()
    } == dict.fromkeys(test_case.expected_message_fragments, True)
    assert cursor.executed_params == ("ANALYTICS", "RAW", *test_case.expected_statuses)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeTableFreshnessMetadataErrorTestCase(
            description="raises when metadata row is missing",
            row=None,
            expected_error_fragment="not found",
        ),
        SnowflakeTableFreshnessMetadataErrorTestCase(
            description="raises when relation is a view",
            row=("VIEW", datetime(2026, 1, 2, 3, 4, 5)),
            expected_error_fragment="only supports physical tables",
        ),
        SnowflakeTableFreshnessMetadataErrorTestCase(
            description="raises when last altered is missing",
            row=("BASE TABLE", None),
            expected_error_fragment="missing LAST_ALTERED",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_unsupported_relation_when_getting_freshness_metadata_then_raises_clear_error(
    test_case: SnowflakeTableFreshnessMetadataErrorTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    cursor: FakeSnowflakeMetadataCursor = FakeSnowflakeMetadataCursor(test_case.row)
    connection: FakeSnowflakeMetadataConnection = FakeSnowflakeMetadataConnection(cursor)

    with pytest.raises(AdapterUserError, match=test_case.expected_error_fragment):
        adapter.get_table_freshness_metadata(
            connection=connection,
            database="ANALYTICS",
            schema="RAW",
            name="ORDERS",
        )

    assert cursor.closed is True


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRenderPythonFunctionTestCase(
            description="renders Python UDF DDL with runtime handler and packages",
            expected_sql=(
                "CREATE OR REPLACE FUNCTION "
                "udf_db.udf_schema.is_positive_int(a_string STRING)\n"
                "RETURNS INTEGER\n"
                "LANGUAGE PYTHON\n"
                "RUNTIME_VERSION = '3.11'\n"
                "HANDLER = 'main'\n"
                "PACKAGES = ('numpy','pandas==1.5.0')\n"
                "AS $$\n"
                "def main(a_string):\n"
                "    return 1 if a_string else 0\n"
                "$$"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_python_function_when_rendering_then_snowflake_returns_expected_ddl(
    test_case: SnowflakeRenderPythonFunctionTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    statements: tuple[str, ...] = adapter.render_create_function(
        destination="udf_db.udf_schema.is_positive_int",
        arguments=(FunctionArgument(name="a_string", type="STRING"),),
        returns="INTEGER",
        body_sql="def main(a_string):\n    return 1 if a_string else 0",
        language=FunctionLanguage.PYTHON,
        runtime_version="3.11",
        entry_point="main",
        packages=("numpy", "pandas==1.5.0"),
    )

    assert statements == (test_case.expected_sql,)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRenderTableFunctionTestCase(
            description="renders table function DDL with explicit Snowflake return columns",
            expected_sql=(
                "CREATE OR REPLACE FUNCTION analytics.customer_orders(p_customer_id INTEGER)\n"
                "RETURNS TABLE (order_id INTEGER)\n"
                "AS $$\nSELECT order_id FROM analytics.fact_orders\n"
                "WHERE customer_id = p_customer_id\n$$"
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_table_function_when_rendering_then_snowflake_returns_expected_ddl(
    test_case: SnowflakeRenderTableFunctionTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    statements: tuple[str, ...] = adapter.render_create_function(
        destination="analytics.customer_orders",
        arguments=(FunctionArgument(name="p_customer_id", type="INTEGER"),),
        returns="TABLE",
        body_sql=("SELECT order_id FROM analytics.fact_orders\nWHERE customer_id = p_customer_id"),
        return_columns=(FunctionReturnColumn(name="order_id", type="INTEGER"),),
    )

    assert statements == (test_case.expected_sql,)


PYTHON_TABLE_FUNCTION_BODY: str = (
    "def main(readings):\n"
    "    readings = readings.sort_values('ts')\n"
    "    readings['total'] = readings['amount'] * 2\n"
    "    return readings[RETURNED_COLUMNS]"
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakePythonTableFunctionTestCase(
            description="a polars function converts each partition and adds polars and pyarrow",
            dataframe="polars",
            packages=("numpy", "polars==1.20.0"),
            expected_sql=(
                "CREATE OR REPLACE FUNCTION analytics.order_totals(ts INTEGER, amount FLOAT)\n"
                "RETURNS TABLE (ts INTEGER, total FLOAT)\n"
                "LANGUAGE PYTHON\n"
                "RUNTIME_VERSION = '3.12'\n"
                "HANDLER = '_SqbHandler'\n"
                "PACKAGES = ('numpy','polars==1.20.0','pandas','pyarrow')\n"
                "AS $$\n"
                f"{PYTHON_TABLE_FUNCTION_BODY}\n"
                "\n"
                "import pandas as _sqb_pandas\n"
                "import polars as _sqb_polars\n"
                "from _snowflake import vectorized as _sqb_vectorized\n"
                "\n"
                "\n"
                "class _SqbHandler:\n"
                "    @_sqb_vectorized(input=_sqb_pandas.DataFrame)\n"
                "    def end_partition(self, _sqb_partition):\n"
                "        _sqb_partition.columns = ['ts', 'amount']\n"
                "        _sqb_result = main(_sqb_polars.from_pandas(_sqb_partition))\n"
                "        _sqb_returned = list(_sqb_result.columns)\n"
                "        _sqb_expected = ['ts', 'total']\n"
                "        _sqb_missing = [name for name in _sqb_expected if name not in _sqb_returned]\n"
                "        _sqb_extra = [name for name in _sqb_returned if name not in _sqb_expected]\n"
                "        _sqb_repeated = sorted(\n"
                "            {name for name in _sqb_returned if _sqb_returned.count(name) > 1}\n"
                "        )\n"
                "        if _sqb_missing or _sqb_extra or _sqb_repeated:\n"
                "            raise ValueError(\n"
                '                f"table function main returned columns "\n'
                '                f"{_sqb_returned}, but its "\n'
                '                f"returns declare {_sqb_expected}: missing {_sqb_missing}, "\n'
                '                f"extra {_sqb_extra}, repeated {_sqb_repeated}"\n'
                "            )\n"
                "        return _sqb_result.select(_sqb_expected).to_pandas()\n"
                "$$"
            ),
        ),
        SnowflakePythonTableFunctionTestCase(
            description="a pandas function receives the partition as it arrives",
            dataframe="pandas",
            packages=(),
            expected_sql=(
                "CREATE OR REPLACE FUNCTION analytics.order_totals(ts INTEGER, amount FLOAT)\n"
                "RETURNS TABLE (ts INTEGER, total FLOAT)\n"
                "LANGUAGE PYTHON\n"
                "RUNTIME_VERSION = '3.12'\n"
                "HANDLER = '_SqbHandler'\n"
                "PACKAGES = ('pandas')\n"
                "AS $$\n"
                f"{PYTHON_TABLE_FUNCTION_BODY}\n"
                "\n"
                "import pandas as _sqb_pandas\n"
                "from _snowflake import vectorized as _sqb_vectorized\n"
                "\n"
                "\n"
                "class _SqbHandler:\n"
                "    @_sqb_vectorized(input=_sqb_pandas.DataFrame)\n"
                "    def end_partition(self, _sqb_partition):\n"
                "        _sqb_partition.columns = ['ts', 'amount']\n"
                "        _sqb_result = main(_sqb_partition)\n"
                "        _sqb_returned = list(_sqb_result.columns)\n"
                "        _sqb_expected = ['ts', 'total']\n"
                "        _sqb_missing = [name for name in _sqb_expected if name not in _sqb_returned]\n"
                "        _sqb_extra = [name for name in _sqb_returned if name not in _sqb_expected]\n"
                "        _sqb_repeated = sorted(\n"
                "            {name for name in _sqb_returned if _sqb_returned.count(name) > 1}\n"
                "        )\n"
                "        if _sqb_missing or _sqb_extra or _sqb_repeated:\n"
                "            raise ValueError(\n"
                '                f"table function main returned columns "\n'
                '                f"{_sqb_returned}, but its "\n'
                '                f"returns declare {_sqb_expected}: missing {_sqb_missing}, "\n'
                '                f"extra {_sqb_extra}, repeated {_sqb_repeated}"\n'
                "            )\n"
                "        return _sqb_result[_sqb_expected]\n"
                "$$"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_python_table_function_when_rendering_then_snowflake_wraps_it_in_a_partition_handler(
    test_case: SnowflakePythonTableFunctionTestCase,
) -> None:
    statements: tuple[str, ...] = SnowflakeAdapter().render_create_function(
        destination="analytics.order_totals",
        arguments=(
            FunctionArgument(name="ts", type="INTEGER"),
            FunctionArgument(name="amount", type="FLOAT"),
        ),
        returns="TABLE",
        body_sql=PYTHON_TABLE_FUNCTION_BODY,
        return_columns=(
            FunctionReturnColumn(name="ts", type="INTEGER"),
            FunctionReturnColumn(name="total", type="FLOAT"),
        ),
        language=FunctionLanguage.PYTHON,
        runtime_version="3.12",
        entry_point="main",
        packages=test_case.packages,
        dataframe=test_case.dataframe,
    )

    assert statements == (test_case.expected_sql,)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeTableFunctionRunTestCase(
            description=(
                "arguments are named and the declared columns return in their order, even for"
                " an entry point named like a handler variable"
            ),
            returned_columns=("total", "ts"),
            expected_rows=((1, 40.0), (2, 20.0)),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_pandas_table_function_when_a_partition_runs_then_declared_columns_return_in_order(
    test_case: SnowflakeTableFunctionRunTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    rows: tuple[tuple[object, ...], ...] = run_python_table_function(
        statement=pandas_order_totals_statement(),
        returned_columns=test_case.returned_columns,
        monkeypatch=monkeypatch,
    )

    assert rows == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeTableFunctionColumnsErrorTestCase(
            description="a missing and an extra column are both named",
            returned_columns=("ts", "amount"),
            expected_error=(
                r"table function result returned columns \['ts', 'amount'\], but its returns "
                r"declare \['ts', 'total'\]: missing \['total'\], extra \['amount'\], "
                r"repeated \[\]"
            ),
        ),
        SnowflakeTableFunctionColumnsErrorTestCase(
            description="a column returned twice is named",
            returned_columns=("ts", "total", "total"),
            expected_error=(
                r"table function result returned columns \['ts', 'total', 'total'\], but its "
                r"returns declare \['ts', 'total'\]: missing \[\], extra \[\], "
                r"repeated \['total'\]"
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_pandas_table_function_when_columns_differ_then_missing_and_extra_are_named(
    test_case: SnowflakeTableFunctionColumnsErrorTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    with pytest.raises(ValueError, match=test_case.expected_error):
        run_python_table_function(
            statement=pandas_order_totals_statement(),
            returned_columns=test_case.returned_columns,
            monkeypatch=monkeypatch,
        )


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeSchemaDiffTestCase(
            description="treats semantically equivalent numeric types as unchanged",
            expected_result=SchemaDiffResult(),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_equivalent_types_when_diffing_schema_then_snowflake_ignores_alias_only_changes(
    test_case: SnowflakeSchemaDiffTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    monkeypatch.setattr(
        adapter,
        "describe_relation",
        describe_equivalent_numeric_relation,
    )

    result: SchemaDiffResult = adapter.diff_schema(
        connection=object(),
        left="left_relation",
        right="right_relation",
    )

    assert result == test_case.expected_result


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeQueryColumnTypesTestCase(
            description="numbers carry precision and scale, other types their name",
            cursor_description=(
                ("ORDER_ID", 0, None, None, 38, 0, False),
                ("AMOUNT", 0, None, None, 10, 2, True),
                ("STATUS", 2, None, 16777216, None, None, True),
                ("ORDERED_AT", 8, None, None, 0, 9, True),
            ),
            expected_types=("NUMBER(38,0)", "NUMBER(10,2)", "TEXT", "TIMESTAMP_NTZ"),
        ),
        SnowflakeQueryColumnTypesTestCase(
            description="an unknown type code has no name",
            cursor_description=(("PAYLOAD", 99, None, None, None, None, True),),
            expected_types=(None,),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_result_metadata_when_querying_then_column_types_are_named(
    test_case: SnowflakeQueryColumnTypesTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    cursor: FakeSnowflakeQueryCursor = FakeSnowflakeQueryCursor(
        description=test_case.cursor_description,
        rows=[tuple(None for _ in test_case.cursor_description)],
    )

    result: QueryResult = adapter.query(
        connection=FakeSnowflakeDescribeConnection(cursor), sql="SELECT 1", limit=20
    )

    assert result.column_types == test_case.expected_types


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeQueryColumnNamesTestCase(
            description="preserves Snowflake cursor output column names",
            cursor_description=(("ID",), ("FIRST_NAME",), ("CREATED_AT",)),
            expected_columns=("ID", "FIRST_NAME", "CREATED_AT"),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_query_metadata_when_getting_column_names_then_preserves_cursor_names(
    test_case: SnowflakeQueryColumnNamesTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    cursor: FakeSnowflakeDescribeCursor = FakeSnowflakeDescribeCursor(
        description=test_case.cursor_description
    )
    connection: FakeSnowflakeDescribeConnection = FakeSnowflakeDescribeConnection(cursor)

    columns: tuple[str, ...] = adapter.query_column_names(
        connection=connection,
        sql="SELECT 1 AS id, 'Ada' AS first_name, CURRENT_TIMESTAMP AS created_at",
    )

    assert columns == test_case.expected_columns
    assert cursor.closed is True


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeLoadSeedTestCase(
            description="loads seed with default quote character",
            csv_text='id,name\n1,"Liege waffle"\n',
            expected_rows=[("1", "Liege waffle")],
        ),
        SnowflakeLoadSeedTestCase(
            description="loads empty seed fields as null",
            csv_text="id,name\n,\n",
            expected_rows=[(None, None)],
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_default_seed_csv_settings_when_loading_seed_then_uses_python_csv_defaults(
    test_case: SnowflakeLoadSeedTestCase,
    tmp_path: Path,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    cursor: FakeSnowflakeDescribeCursor = FakeSnowflakeDescribeCursor(description=())
    connection: FakeSnowflakeDescribeConnection = FakeSnowflakeDescribeConnection(cursor)
    seed_file: Path = tmp_path / "waffle_types.csv"
    seed_file.write_text(test_case.csv_text, encoding="utf-8")

    adapter.load_seed(
        connection=connection,
        destination="dev.waffle_types",
        file_path=seed_file,
        columns=(
            ColumnInfo(name="id", type="INTEGER"),
            ColumnInfo(name="name", type="VARCHAR"),
        ),
        replace=False,
        statement_recorder=StatementRecorder(),
    )

    assert cursor.executemany_rows == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRelationAgeMetadataTestCase(
            description="local-offset table timestamps are normalized to UTC",
            relation_type="BASE TABLE",
            created=datetime(2026, 8, 1, 3, 0, tzinfo=timezone(timedelta(hours=-7))),
            last_altered=datetime(2026, 8, 2, 12, 30, tzinfo=timezone(timedelta(hours=2))),
            expected_created_at=datetime(2026, 8, 1, 10, 0, tzinfo=UTC),
            expected_last_altered_at=datetime(2026, 8, 2, 10, 30, tzinfo=UTC),
        ),
        SnowflakeRelationAgeMetadataTestCase(
            description="view timestamps are read and naive values are treated as UTC",
            relation_type="VIEW",
            created=datetime(2026, 8, 1, 3, 0),
            last_altered=datetime(2026, 8, 3, 4, 0),
            expected_created_at=datetime(2026, 8, 1, 3, 0, tzinfo=UTC),
            expected_last_altered_at=datetime(2026, 8, 3, 4, 0, tzinfo=UTC),
        ),
        SnowflakeRelationAgeMetadataTestCase(
            description="missing timestamps stay unknown",
            relation_type="VIEW",
            created=None,
            last_altered=None,
            expected_created_at=None,
            expected_last_altered_at=None,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_relation_timestamps_when_listing_then_exposes_utc_age_metadata(
    test_case: SnowflakeRelationAgeMetadataTestCase,
) -> None:
    cursor: FakeSnowflakeMetadataCursor = FakeSnowflakeMetadataCursor(
        rows=[
            (
                "OLD_ORDERS",
                "DEV_ORDERS",
                test_case.relation_type,
                "NO",
                test_case.created,
                test_case.last_altered,
                None,
            )
        ]
    )
    adapter: SnowflakeAdapter = SnowflakeAdapter()

    relations: tuple[Any, ...] = adapter.list_relations(
        connection=cast(Any, FakeSnowflakeMetadataConnection(cursor)),
        database="ANALYTICS",
        schemas=("DEV_ORDERS",),
    )

    assert adapter.supports_relation_age_metadata() is True
    assert relations[0].created_at == test_case.expected_created_at
    assert relations[0].last_altered_at == test_case.expected_last_altered_at
    assert (str(relations[0].created_at), str(relations[0].last_altered_at)) == (
        str(test_case.expected_created_at),
        str(test_case.expected_last_altered_at),
    )


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeSchemaExistsTestCase(
            description="an unquoted name finds the schema Snowflake stores in upper case",
            schema="staging",
            cursor=FakeSnowflakeQueryCursor((("name",),), [("STAGING",)]),
            expected_exists=True,
            expected_sql_fragment="SHOW SCHEMAS LIKE 'STAGING' IN DATABASE",
        ),
        SnowflakeSchemaExistsTestCase(
            description="a quoted mixed-case name is not the upper-case schema LIKE also lists",
            schema='"Staging"',
            cursor=FakeSnowflakeQueryCursor((("name",),), [("STAGING",)]),
            expected_exists=False,
            expected_sql_fragment="SHOW SCHEMAS LIKE 'Staging' IN DATABASE",
        ),
        SnowflakeSchemaExistsTestCase(
            description="a quoted mixed-case name finds itself beside its upper-case neighbour",
            schema='"Staging"',
            cursor=FakeSnowflakeQueryCursor((("name",),), [("STAGING",), ("Staging",)]),
            expected_exists=True,
            expected_sql_fragment="SHOW SCHEMAS LIKE 'Staging' IN DATABASE",
        ),
        SnowflakeSchemaExistsTestCase(
            description="an underscore is escaped, and a neighbour it would match is not the schema",
            schema="stg_a",
            cursor=FakeSnowflakeQueryCursor((("name",),), [("STGXA",)]),
            expected_exists=False,
            expected_sql_fragment="SHOW SCHEMAS LIKE 'STG\\\\_A' IN DATABASE",
        ),
        SnowflakeSchemaExistsTestCase(
            description="an underscore schema finds itself",
            schema="stg_a",
            cursor=FakeSnowflakeQueryCursor((("name",),), [("STG_A",)]),
            expected_exists=True,
            expected_sql_fragment="SHOW SCHEMAS LIKE 'STG\\\\_A' IN DATABASE",
        ),
        SnowflakeSchemaExistsTestCase(
            description="a percent sign is escaped",
            schema='"p%q"',
            cursor=FakeSnowflakeQueryCursor((("name",),), [("pZq",)]),
            expected_exists=False,
            expected_sql_fragment="SHOW SCHEMAS LIKE 'p\\\\%q' IN DATABASE",
        ),
        SnowflakeSchemaExistsTestCase(
            description="a missing database holds no schema",
            schema="staging",
            cursor=FakeSnowflakeMissingObjectCursor((("name",),), []),
            expected_exists=False,
            expected_sql_fragment="SHOW SCHEMAS LIKE 'STAGING' IN DATABASE",
        ),
        SnowflakeSchemaExistsTestCase(
            description="a name with a backslash reads the information schema",
            schema="stag\\ing",
            cursor=FakeSnowflakeMetadataCursor(row=(1,)),
            expected_exists=True,
            expected_sql_fragment="information_schema.schemata",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_schema_when_checking_existence_then_show_needs_no_running_warehouse(
    test_case: SnowflakeSchemaExistsTestCase,
) -> None:
    connection: FakeSnowflakeDescribeConnection = FakeSnowflakeDescribeConnection(
        cast(Any, test_case.cursor)
    )

    exists: bool = SnowflakeAdapter().schema_exists(
        connection=cast(Any, connection), database="ANALYTICS", schema=test_case.schema
    )

    assert exists is test_case.expected_exists
    assert test_case.expected_sql_fragment in str(cast(Any, test_case.cursor).executed_sql)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeEnsureSchemaTestCase(
            description="an existing schema is not created, so its owner needs no CREATE SCHEMA",
            schema="stg_a",
            listed=[("STG_A",)],
            expected_statements=(),
        ),
        SnowflakeEnsureSchemaTestCase(
            description="a schema only a LIKE neighbour matches is created",
            schema="stg_a",
            listed=[("STGXA",)],
            expected_statements=("CREATE SCHEMA IF NOT EXISTS ANALYTICS.stg_a",),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_schema_when_ensuring_it_then_only_a_missing_one_is_created(
    test_case: SnowflakeEnsureSchemaTestCase,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    connection: FakeSnowflakeDescribeConnection = FakeSnowflakeDescribeConnection(
        FakeSnowflakeQueryCursor((("name",),), test_case.listed)
    )
    recorder: StatementRecorder = StatementRecorder()
    executed: list[str] = []

    with patch.object(
        adapter, "execute", side_effect=lambda *, connection, sql: executed.append(sql)
    ):
        adapter.ensure_schema(
            connection=connection,
            database="ANALYTICS",
            schema=test_case.schema,
            statement_recorder=recorder,
        )

    assert tuple(executed) == test_case.expected_statements


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeSeedReplaceTestCase(
            description="one table drop clears the old table, with no separate view drop",
            expected_statements=(
                "DROP TABLE IF EXISTS dev.waffle_types",
                'CREATE TRANSIENT TABLE dev.waffle_types ("ID" INTEGER, "NAME" VARCHAR)',
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_seed_replacing_its_table_when_loading_then_it_drops_only_the_table(
    test_case: SnowflakeSeedReplaceTestCase,
    tmp_path: Path,
) -> None:
    adapter: SnowflakeAdapter = SnowflakeAdapter()
    cursor: FakeSnowflakeDescribeCursor = FakeSnowflakeDescribeCursor(description=())
    connection: FakeSnowflakeDescribeConnection = FakeSnowflakeDescribeConnection(cursor)
    seed_file: Path = tmp_path / "waffle_types.csv"
    seed_file.write_text("id,name\n1,Liege\n", encoding="utf-8")
    executed: list[str] = []

    with patch.object(
        adapter, "execute", side_effect=lambda *, connection, sql: executed.append(sql)
    ):
        adapter.load_seed(
            connection=connection,
            destination="dev.waffle_types",
            file_path=seed_file,
            columns=(
                ColumnInfo(name="id", type="INTEGER"),
                ColumnInfo(name="name", type="VARCHAR"),
            ),
            replace=True,
            statement_recorder=StatementRecorder(),
        )

    assert tuple(executed) == test_case.expected_statements, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeSessionQueryTagTestCase(
            description="a QUERY_TAG in session_parameters is kept under session in SQLBuild's tag",
            session_parameters={"query_tag": "team-finance"},
            expected_session_prefix="team-finance",
        ),
        SnowflakeSessionQueryTagTestCase(
            description="without a session QUERY_TAG the tag has no session key",
            session_parameters={"TIMEZONE": "UTC"},
            expected_session_prefix="",
        ),
        SnowflakeSessionQueryTagTestCase(
            description="a long session QUERY_TAG is cut so the tag fits Snowflake's 2,000",
            session_parameters={"QUERY_TAG": "x" * 3000},
            expected_session_prefix="x" * 20,
        ),
        SnowflakeSessionQueryTagTestCase(
            description="the user's query_tag sits under user beside the session's tag",
            session_parameters={"QUERY_TAG": "team-finance"},
            user_text="nightly loads",
            expected_session_prefix="team-finance",
            expected_user="nightly loads",
        ),
        SnowflakeSessionQueryTagTestCase(
            description="over 2,000 characters the session's tag is cut before the user's text",
            session_parameters={"QUERY_TAG": "x" * 3000},
            user_text="nightly loads",
            expected_session_prefix="x" * 20,
            expected_user="nightly loads",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_session_query_tag_when_executing_then_sqlbuild_tag_keeps_it(
    test_case: SnowflakeSessionQueryTagTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    raw_connection: FakeSnowflakeRawConnection
    _, raw_connection = install_fake_snowflake_connector(monkeypatch)
    sent: list[dict[str, Any]] = []

    def execute(sql: str, **kwargs: Any) -> FakeSnowflakeRawConnection:
        del sql
        sent.append(kwargs)
        return raw_connection

    monkeypatch.setattr(raw_connection, "execute", execute)
    connection: Any = SnowflakeAdapter().connect(
        {"account": "acct", "user": "u", "session_parameters": test_case.session_parameters}
    )

    with user_query_tag_scope(text=test_case.user_text):
        connection.execute("SELECT 1")

    statement_params: Any = sent[-1]["_statement_params"]
    tag: dict[str, object] = json.loads(statement_params["QUERY_TAG"])
    assert len(statement_params["QUERY_TAG"]) <= 2000
    assert tag["app"] == "sqlbuild"
    assert str(tag.get("session", ""))[:20] == test_case.expected_session_prefix
    assert tag.get("user", "") == test_case.expected_user


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeUntaggedStatementTestCase(
            description="a statement sent again without the tag Snowflake rejected is reported",
            rejections=1,
            expected_reports=1,
        ),
        SnowflakeUntaggedStatementTestCase(
            description="a tagged statement is not",
            rejections=0,
            expected_reports=0,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_snowflake_rejecting_the_tag_when_executing_then_the_untagged_statement_is_reported(
    test_case: SnowflakeUntaggedStatementTestCase,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    raw_connection: FakeSnowflakeRawConnection
    _, raw_connection = install_fake_snowflake_connector(monkeypatch)

    def reject() -> FakeSnowflakeRawConnection:
        raise RuntimeError("Invalid value for parameter QUERY_TAG")

    outcomes: Iterator[Callable[[], FakeSnowflakeRawConnection]] = iter(
        [reject] * test_case.rejections + [lambda: raw_connection]
    )
    monkeypatch.setattr(raw_connection, "execute", lambda sql, **kwargs: next(outcomes)())
    connection: Any = SnowflakeAdapter().connect({"account": "acct", "user": "u"})
    reports: list[None] = []

    with invocation_tags_scope(untagged_listener=lambda: reports.append(None)):
        connection.execute("SELECT 1")

    assert len(reports) == test_case.expected_reports, test_case.description
