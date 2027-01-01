from __future__ import annotations

import time
from datetime import datetime
from pathlib import Path
from typing import Any

import pytest

from sqlbuild._native import (
    InferredNullability,
    SourceFreshnessValueKind,
    normalize_source_freshness_data_version,
    source_freshness_data_version_hash,
)
from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import (
    ColumnInfo,
    ExpressionInferenceProfile,
    QueryResult,
    RowDiffResult,
    RowDiffSampleCell,
    RowDiffSampleRow,
    SchemaDiffResult,
    TableFreshnessMetadata,
    TableFreshnessRequest,
)
from sqlbuild.adapter.contract.types import FunctionNullabilityRule
from sqlbuild.adapters.snowflake.classes.snowflake_adapter import SnowflakeAdapter
from tests.integration.src.sqlbuild.adapters.snowflake._test_types import (
    SnowflakeBuildFlowTestCase,
    SnowflakeExpressionNullabilityRuleTestCase,
    SnowflakeMergeTestCase,
    SnowflakeQueryTestCase,
    SnowflakeRowDiffSampleTestCase,
    SnowflakeRowDiffTestCase,
    SnowflakeSchemaDiffTestCase,
    SnowflakeSchemaIntrospectionTestCase,
    SnowflakeTableFreshnessMetadataTestCase,
    SnowflakeTimestampCursorLiteralTestCase,
)
from tests.integration.src.sqlbuild.adapters.snowflake.helpers import (
    build_statement_recorder,
    execute_statements,
    fetch_rows,
    qualified_name,
    write_seed_file,
)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeExpressionNullabilityRuleTestCase(
            description="UPPER preserves non-null literal",
            function_name="UPPER",
            sql_expression="UPPER('ready')",
            rule_args=(InferredNullability.NON_NULL,),
            expected_nullability=InferredNullability.NON_NULL,
            expected_is_null=False,
        ),
        SnowflakeExpressionNullabilityRuleTestCase(
            description="UPPER preserves nullable input",
            function_name="UPPER",
            sql_expression="UPPER(CAST(NULL AS VARCHAR))",
            rule_args=(InferredNullability.NULLABLE,),
            expected_nullability=InferredNullability.NULLABLE,
            expected_is_null=True,
        ),
        SnowflakeExpressionNullabilityRuleTestCase(
            description="IFF with non-null result branches is non-null",
            function_name="IFF",
            sql_expression="IFF(TRUE, 'yes', 'no')",
            rule_args=(
                InferredNullability.UNKNOWN,
                InferredNullability.NON_NULL,
                InferredNullability.NON_NULL,
            ),
            expected_nullability=InferredNullability.NON_NULL,
            expected_is_null=False,
        ),
        SnowflakeExpressionNullabilityRuleTestCase(
            description="IFF with nullable result branch can be null",
            function_name="IFF",
            sql_expression="IFF(TRUE, CAST(NULL AS VARCHAR), 'no')",
            rule_args=(
                InferredNullability.UNKNOWN,
                InferredNullability.NULLABLE,
                InferredNullability.NON_NULL,
            ),
            expected_nullability=InferredNullability.NULLABLE,
            expected_is_null=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_expression_rule_when_querying_then_snowflake_matches_nullability_expectation(
    test_case: SnowflakeExpressionNullabilityRuleTestCase,
    adapter: SnowflakeAdapter,
    connection: Any,
) -> None:
    profile: ExpressionInferenceProfile = adapter.expression_inference_profile()
    rule: FunctionNullabilityRule | None = profile.function_nullability_rule(
        test_case.function_name
    )
    assert rule is not None

    result: QueryResult = adapter.query(
        connection=connection,
        sql=f"SELECT {test_case.sql_expression} IS NULL AS is_null",
        limit=None,
    )

    assert rule(test_case.rule_args) == test_case.expected_nullability
    assert result.rows == ((test_case.expected_is_null,),)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeQueryTestCase(
            description="returns rows and truncation for limited query",
            sql=(
                "SELECT * FROM ("
                "SELECT 1 AS id, 'alice' AS name UNION ALL "
                "SELECT 2 AS id, 'bob' AS name"
                ") ORDER BY id"
            ),
            limit=1,
            expected_result=QueryResult(
                columns=("ID", "NAME"),
                rows=((1, "alice"),),
                truncated=True,
            ),
        ),
        SnowflakeQueryTestCase(
            description="returns ok result for ddl query",
            sql="CREATE OR REPLACE TEMP TABLE __sqb_query_temp (id INTEGER)",
            limit=20,
            expected_result=QueryResult(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sql_when_querying_then_returns_expected_result(
    test_case: SnowflakeQueryTestCase,
    adapter: SnowflakeAdapter,
    connection: Any,
) -> None:
    result: QueryResult = adapter.query(
        connection=connection, sql=test_case.sql, limit=test_case.limit
    )

    assert result == test_case.expected_result


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeTimestampCursorLiteralTestCase(
            description="UTC cursor matches TZ and NTZ columns in Los Angeles session",
            value="2026-09-14 00:00:00.000Z",
            expected_row=(True, True),
        ),
        SnowflakeTimestampCursorLiteralTestCase(
            description="offset cursor preserves instant for TZ columns in Los Angeles session",
            value="2026-09-14T08:00:00+08:00",
            expected_row=(True, False),
        ),
        SnowflakeTimestampCursorLiteralTestCase(
            description="naive cursor reads as session time for TZ columns and as written for NTZ ones",
            value="2026-09-14T00:00:00",
            expected_row=(False, True),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_timezone_cursor_when_rendering_in_los_angeles_session_then_uses_column_semantics(
    test_case: SnowflakeTimestampCursorLiteralTestCase,
    adapter: SnowflakeAdapter,
    connection: Any,
) -> None:
    adapter.execute(connection=connection, sql="ALTER SESSION SET TIMEZONE = 'America/Los_Angeles'")
    literal: str = adapter.render_cursor_bound_literal(
        value=test_case.value,
        cursor_type="timestamp",
    )

    result: QueryResult = adapter.query(
        connection=connection,
        sql=(
            "SELECT TO_TIMESTAMP_TZ('2026-09-14 00:00:00 +00:00') = "
            f"{literal} AS tz_matches, "
            "TO_TIMESTAMP_NTZ('2026-09-14 00:00:00') = "
            f"{literal} AS ntz_matches"
        ),
        limit=None,
    )

    assert result.rows == (test_case.expected_row,)


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeSchemaIntrospectionTestCase(
            description="discovers created table and view metadata",
            setup_sql=(
                "CREATE OR REPLACE TABLE orders (id NUMBER, amount NUMBER(10,2))",
                "CREATE OR REPLACE VIEW orders_view AS SELECT id, amount FROM orders",
            ),
            expected_relation_exists=True,
            expected_schema_exists=True,
            expected_relation_names=("orders", "orders_view"),
            expected_columns=(
                ColumnInfo(name="id", type="NUMBER(38,0)"),
                ColumnInfo(name="amount", type="NUMBER(10,2)"),
            ),
            expected_all_columns={
                "orders": (
                    ColumnInfo(name="id", type="NUMBER(38,0)"),
                    ColumnInfo(name="amount", type="NUMBER(10,2)"),
                )
            },
            expected_query_column_names=("ORDER_ID", "STATUS"),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_relations_when_introspecting_then_returns_expected_metadata(
    test_case: SnowflakeSchemaIntrospectionTestCase,
    adapter: SnowflakeAdapter,
    connection: Any,
    snowflake_database: str,
    snowflake_schema: str,
) -> None:
    orders_relation: str = qualified_name(
        database=snowflake_database,
        schema=snowflake_schema,
        name="orders",
    )
    orders_view_relation: str = qualified_name(
        database=snowflake_database,
        schema=snowflake_schema,
        name="orders_view",
    )
    rewritten_statements: tuple[str, ...] = tuple(
        statement.replace("TABLE orders ", f"TABLE {orders_relation} ", 1)
        .replace("VIEW orders_view ", f"VIEW {orders_view_relation} ", 1)
        .replace("FROM orders", f"FROM {orders_relation}", 1)
        for statement in test_case.setup_sql
    )
    execute_statements(adapter=adapter, connection=connection, statements=rewritten_statements)

    relation_exists: bool = adapter.relation_exists(
        connection=connection,
        database=snowflake_database,
        schema=snowflake_schema,
        name="orders",
    )
    schema_exists: bool = adapter.schema_exists(
        connection=connection,
        database=snowflake_database,
        schema=snowflake_schema,
    )
    relation_names: tuple[str, ...] = tuple(
        relation.name
        for relation in adapter.list_relations(
            connection=connection,
            database=snowflake_database,
            schemas=(snowflake_schema,),
        )
    )
    columns: tuple[ColumnInfo, ...] = adapter.get_columns(
        connection=connection,
        database=snowflake_database,
        schema=snowflake_schema,
        name="orders",
    )
    all_columns: dict[str, tuple[ColumnInfo, ...]] = adapter.get_all_columns(
        connection=connection,
        database=snowflake_database,
        schemas=(snowflake_schema,),
        names=("orders",),
    )
    query_column_names: tuple[str, ...] = adapter.query_column_names(
        connection=connection,
        sql="SELECT * FROM (SELECT 1 AS order_id, 'ok' AS status) AS named_rows",
    )
    described_columns: tuple[ColumnInfo, ...] = adapter.describe_relation(
        connection=connection, relation=orders_relation
    )

    assert relation_exists == test_case.expected_relation_exists
    assert schema_exists == test_case.expected_schema_exists
    assert tuple(sorted(relation_names)) == tuple(sorted(test_case.expected_relation_names))
    assert columns == test_case.expected_columns
    assert all_columns == test_case.expected_all_columns
    assert query_column_names == test_case.expected_query_column_names
    assert described_columns == test_case.expected_columns


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeTableFreshnessMetadataTestCase(
            description="table freshness metadata advances after table DML",
            expected_value_kind="timestamp",
            expected_supports_metadata=True,
            expected_data_version_type=datetime,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_table_dml_when_getting_freshness_metadata_then_last_altered_advances(
    test_case: SnowflakeTableFreshnessMetadataTestCase,
    adapter: SnowflakeAdapter,
    connection: Any,
    snowflake_database: str,
    snowflake_schema: str,
) -> None:
    table_name: str = "freshness_orders"
    table_target: str = qualified_name(
        database=snowflake_database,
        schema=snowflake_schema,
        name=table_name,
    )
    execute_statements(
        adapter=adapter,
        connection=connection,
        statements=(
            f"CREATE OR REPLACE TABLE {table_target} (id NUMBER)",
            f"INSERT INTO {table_target} VALUES (1)",
        ),
    )
    initial_metadata: TableFreshnessMetadata = adapter.get_table_freshness_metadata(
        connection=connection,
        database=snowflake_database,
        schema=snowflake_schema,
        name=table_name,
    )
    time.sleep(1)

    adapter.execute(connection=connection, sql=f"INSERT INTO {table_target} VALUES (2)")
    changed_metadata: TableFreshnessMetadata = adapter.get_table_freshness_metadata(
        connection=connection,
        database=snowflake_database,
        schema=snowflake_schema,
        name=table_name,
    )
    batch_request: TableFreshnessRequest = TableFreshnessRequest(
        database=snowflake_database,
        schema=snowflake_schema,
        name=table_name,
    )
    batch_metadata: TableFreshnessMetadata = adapter.get_tables_freshness_metadata(
        connection=connection,
        requests=(batch_request,),
    )[batch_request]

    assert adapter.supports_table_freshness_metadata() is test_case.expected_supports_metadata
    assert initial_metadata.value_kind == test_case.expected_value_kind
    assert changed_metadata.value_kind == test_case.expected_value_kind
    assert batch_metadata.value_kind == test_case.expected_value_kind
    assert isinstance(initial_metadata.data_version, test_case.expected_data_version_type)
    assert isinstance(changed_metadata.data_version, test_case.expected_data_version_type)
    assert isinstance(batch_metadata.data_version, test_case.expected_data_version_type)
    assert changed_metadata.data_version > initial_metadata.data_version
    initial_hash: str = source_freshness_data_version_hash(
        source_name="raw_orders",
        strategy="adapter",
        data_version=normalize_source_freshness_data_version(
            value=initial_metadata.data_version,
            value_kind=SourceFreshnessValueKind(initial_metadata.value_kind),
        ),
        value_kind=SourceFreshnessValueKind(initial_metadata.value_kind),
    )
    repeated_initial_hash: str = source_freshness_data_version_hash(
        source_name="raw_orders",
        strategy="adapter",
        data_version=normalize_source_freshness_data_version(
            value=initial_metadata.data_version,
            value_kind=SourceFreshnessValueKind(initial_metadata.value_kind),
        ),
        value_kind=SourceFreshnessValueKind(initial_metadata.value_kind),
    )
    changed_hash: str = source_freshness_data_version_hash(
        source_name="raw_orders",
        strategy="adapter",
        data_version=normalize_source_freshness_data_version(
            value=changed_metadata.data_version,
            value_kind=SourceFreshnessValueKind(changed_metadata.value_kind),
        ),
        value_kind=SourceFreshnessValueKind(changed_metadata.value_kind),
    )
    assert repeated_initial_hash == initial_hash
    assert changed_hash != initial_hash


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeSchemaDiffTestCase(
            description="detects added removed and changed column types",
            left_sql=(
                "CREATE OR REPLACE TABLE left_t (id NUMBER, status VARCHAR, old_col BOOLEAN)"
            ),
            right_sql=(
                "CREATE OR REPLACE TABLE right_t (id VARCHAR, status VARCHAR, new_col DATE)"
            ),
            expected_result=SchemaDiffResult(
                added_columns=(ColumnInfo(name="new_col", type="DATE"),),
                removed_columns=(ColumnInfo(name="old_col", type="BOOLEAN"),),
                type_changed_columns=(
                    (
                        ColumnInfo(name="id", type="NUMBER(38,0)"),
                        ColumnInfo(name="id", type="VARCHAR(16777216)"),
                    ),
                ),
            ),
        ),
        SnowflakeSchemaDiffTestCase(
            description="ignores equivalent scalar aliases and detects numeric scale changes",
            left_sql=(
                "CREATE OR REPLACE TABLE left_t ("
                "id NUMBER(38,0), status VARCHAR, amount NUMBER(10,2), widened NUMBER(10,2))"
            ),
            right_sql=(
                "CREATE OR REPLACE TABLE right_t ("
                "id DECIMAL(38,0), status TEXT, amount DECIMAL(10,2), widened DECIMAL(10,3))"
            ),
            expected_result=SchemaDiffResult(
                type_changed_columns=(
                    (
                        ColumnInfo(name="widened", type="NUMBER(10,2)"),
                        ColumnInfo(name="widened", type="NUMBER(10,3)"),
                    ),
                ),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_relations_when_diffing_schema_then_returns_expected_result(
    test_case: SnowflakeSchemaDiffTestCase,
    adapter: SnowflakeAdapter,
    connection: Any,
    snowflake_database: str,
    snowflake_schema: str,
) -> None:
    left_name: str = qualified_name(
        database=snowflake_database, schema=snowflake_schema, name="left_t"
    )
    right_name: str = qualified_name(
        database=snowflake_database, schema=snowflake_schema, name="right_t"
    )
    execute_statements(
        adapter=adapter,
        connection=connection,
        statements=(
            test_case.left_sql.replace("left_t", left_name),
            test_case.right_sql.replace("right_t", right_name),
        ),
    )

    result: SchemaDiffResult = adapter.diff_schema(
        connection=connection, left=left_name, right=right_name
    )

    assert result == test_case.expected_result


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRowDiffTestCase(
            description="detects equal unequal and side-only rows",
            left_sql=(
                "CREATE OR REPLACE TABLE left_t AS "
                "SELECT * FROM ("
                "SELECT 1 AS id, 'a' AS val UNION ALL "
                "SELECT 2 AS id, 'b' AS val UNION ALL "
                "SELECT 3 AS id, 'c' AS val"
                ")"
            ),
            right_sql=(
                "CREATE OR REPLACE TABLE right_t AS "
                "SELECT * FROM ("
                "SELECT 1 AS id, 'a' AS val UNION ALL "
                "SELECT 2 AS id, 'x' AS val UNION ALL "
                "SELECT 4 AS id, 'd' AS val"
                ")"
            ),
            unique_key="id",
            expected_result=RowDiffResult(
                left_count=3,
                right_count=3,
                joined_count=4,
                equal_count=1,
                unequal_count=1,
                left_only_count=1,
                right_only_count=1,
            ),
        ),
        SnowflakeRowDiffTestCase(
            description="counts equal rows for identical tables",
            left_sql=(
                "CREATE OR REPLACE TABLE left_t AS SELECT * FROM (SELECT 1 AS id, 10 AS amount)"
            ),
            right_sql=(
                "CREATE OR REPLACE TABLE right_t AS SELECT * FROM (SELECT 1 AS id, 10 AS amount)"
            ),
            unique_key="id",
            expected_result=RowDiffResult(
                left_count=1,
                right_count=1,
                joined_count=1,
                equal_count=1,
                unequal_count=0,
                left_only_count=0,
                right_only_count=0,
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_relations_when_diffing_rows_then_returns_expected_result(
    test_case: SnowflakeRowDiffTestCase,
    adapter: SnowflakeAdapter,
    connection: Any,
    snowflake_database: str,
    snowflake_schema: str,
) -> None:
    left_name: str = qualified_name(
        database=snowflake_database, schema=snowflake_schema, name="left_t"
    )
    right_name: str = qualified_name(
        database=snowflake_database, schema=snowflake_schema, name="right_t"
    )
    execute_statements(
        adapter=adapter,
        connection=connection,
        statements=(
            test_case.left_sql.replace("left_t", left_name),
            test_case.right_sql.replace("right_t", right_name),
        ),
    )

    result: RowDiffResult = adapter.diff_rows(
        connection=connection,
        left=left_name,
        right=right_name,
        unique_key=test_case.unique_key,
    )

    assert result.left_count == test_case.expected_result.left_count
    assert result.right_count == test_case.expected_result.right_count
    assert result.joined_count == test_case.expected_result.joined_count
    assert result.equal_count == test_case.expected_result.equal_count
    assert result.unequal_count == test_case.expected_result.unequal_count
    assert result.left_only_count == test_case.expected_result.left_only_count
    assert result.right_only_count == test_case.expected_result.right_only_count


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRowDiffSampleTestCase(
            description="returns unequal row samples for changed values",
            left_sql=(
                "CREATE OR REPLACE TABLE left_t AS "
                "SELECT * FROM (SELECT 1 AS id, 'a' AS val UNION ALL SELECT 2 AS id, 'b' AS val)"
            ),
            right_sql=(
                "CREATE OR REPLACE TABLE right_t AS "
                "SELECT * FROM (SELECT 1 AS id, 'x' AS val UNION ALL SELECT 2 AS id, 'b' AS val)"
            ),
            unique_key="id",
            side="left",
            expected_unequal_samples=(
                RowDiffSampleRow(
                    key_values=(("id", 1),),
                    changed_cells=(RowDiffSampleCell(name="val", left_value="a", right_value="x"),),
                ),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_relations_when_sampling_unequal_rows_then_returns_expected_examples(
    test_case: SnowflakeRowDiffSampleTestCase,
    adapter: SnowflakeAdapter,
    connection: Any,
    snowflake_database: str,
    snowflake_schema: str,
) -> None:
    left_name: str = qualified_name(
        database=snowflake_database, schema=snowflake_schema, name="left_t"
    )
    right_name: str = qualified_name(
        database=snowflake_database, schema=snowflake_schema, name="right_t"
    )
    execute_statements(
        adapter=adapter,
        connection=connection,
        statements=(
            test_case.left_sql.replace("left_t", left_name),
            test_case.right_sql.replace("right_t", right_name),
        ),
    )

    unequal_samples: tuple[RowDiffSampleRow, ...] = adapter.sample_unequal_rows(
        connection=connection,
        left=left_name,
        right=right_name,
        unique_key=test_case.unique_key,
        limit=5,
    )

    assert unequal_samples == test_case.expected_unequal_samples


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeRowDiffSampleTestCase(
            description="returns side only key samples",
            left_sql=(
                "CREATE OR REPLACE TABLE left_t AS "
                "SELECT * FROM (SELECT 1 AS id, 'a' AS val UNION ALL SELECT 2 AS id, 'b' AS val)"
            ),
            right_sql=(
                "CREATE OR REPLACE TABLE right_t AS "
                "SELECT * FROM (SELECT 2 AS id, 'b' AS val UNION ALL SELECT 3 AS id, 'c' AS val)"
            ),
            unique_key="id",
            side="left",
            expected_side_only_samples=((("id", 1),),),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_relations_when_sampling_side_only_rows_then_returns_expected_examples(
    test_case: SnowflakeRowDiffSampleTestCase,
    adapter: SnowflakeAdapter,
    connection: Any,
    snowflake_database: str,
    snowflake_schema: str,
) -> None:
    left_name: str = qualified_name(
        database=snowflake_database, schema=snowflake_schema, name="left_t"
    )
    right_name: str = qualified_name(
        database=snowflake_database, schema=snowflake_schema, name="right_t"
    )
    execute_statements(
        adapter=adapter,
        connection=connection,
        statements=(
            test_case.left_sql.replace("left_t", left_name),
            test_case.right_sql.replace("right_t", right_name),
        ),
    )

    side_only_samples: tuple[tuple[tuple[str, object], ...], ...] = adapter.sample_side_only_rows(
        connection=connection,
        left=left_name,
        right=right_name,
        unique_key=test_case.unique_key,
        side=test_case.side,
        limit=5,
    )

    assert side_only_samples == test_case.expected_side_only_samples


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeBuildFlowTestCase(
            description="loads seed csv and builds table from select sql",
            seed_csv="id,name\n1,alice\n2,bob\n",
            expected_rows=((1, "alice"), (2, "bob")),
            expected_statement_count=5,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_seed_and_table_flow_when_materializing_then_returns_expected_rows(
    test_case: SnowflakeBuildFlowTestCase,
    adapter: SnowflakeAdapter,
    connection: Any,
    snowflake_database: str,
    snowflake_schema: str,
    tmp_path: Path,
) -> None:
    seed_path: Path = write_seed_file(
        tmp_path=tmp_path, filename="seed.csv", contents=test_case.seed_csv
    )
    seed_target: str = qualified_name(
        database=snowflake_database, schema=snowflake_schema, name="seed_data"
    )
    table_target: str = qualified_name(
        database=snowflake_database, schema=snowflake_schema, name="built_table"
    )
    recorder: StatementRecorder = build_statement_recorder()

    adapter.load_seed(
        connection=connection,
        destination=seed_target,
        file_path=seed_path,
        columns=(ColumnInfo(name="id", type="INTEGER"), ColumnInfo(name="name", type="VARCHAR")),
        statement_recorder=recorder,
    )
    adapter.create_table_as(
        connection=connection,
        destination=table_target,
        sql=f"SELECT id, name FROM {seed_target} ORDER BY id",
        statement_recorder=recorder,
    )

    rows: tuple[tuple[object, ...], ...] = fetch_rows(
        adapter=adapter,
        connection=connection,
        sql=f"SELECT id, name FROM {table_target} ORDER BY id",
    )

    assert rows == test_case.expected_rows
    assert len(recorder.snapshot()) == test_case.expected_statement_count


@pytest.mark.parametrize(
    "test_case",
    [
        SnowflakeMergeTestCase(
            description="merges source rows into target table",
            target_setup_sql=(
                "CREATE OR REPLACE TABLE merge_target (id NUMBER, val VARCHAR)",
                "INSERT INTO merge_target VALUES (1, 'old'), (2, 'keep')",
            ),
            source_sql=(
                "SELECT * FROM ("
                "SELECT 1 AS id, 'new' AS val UNION ALL "
                "SELECT 3 AS id, 'add' AS val"
                ")"
            ),
            unique_key="id",
            expected_rows=((1, "new"), (2, "keep"), (3, "add")),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_merge_source_when_merging_then_target_matches_expected_rows(
    test_case: SnowflakeMergeTestCase,
    adapter: SnowflakeAdapter,
    connection: Any,
    snowflake_database: str,
    snowflake_schema: str,
) -> None:
    target_name: str = qualified_name(
        database=snowflake_database, schema=snowflake_schema, name="merge_target"
    )
    setup_sql: tuple[str, ...] = tuple(
        statement.replace("merge_target", target_name) for statement in test_case.target_setup_sql
    )
    execute_statements(adapter=adapter, connection=connection, statements=setup_sql)

    adapter.merge(
        connection=connection,
        destination=target_name,
        sql=test_case.source_sql,
        unique_key=test_case.unique_key,
        statement_recorder=build_statement_recorder(),
    )
    rows: tuple[tuple[object, ...], ...] = fetch_rows(
        adapter=adapter,
        connection=connection,
        sql=f"SELECT id, val FROM {target_name} ORDER BY id",
    )

    assert rows == test_case.expected_rows
