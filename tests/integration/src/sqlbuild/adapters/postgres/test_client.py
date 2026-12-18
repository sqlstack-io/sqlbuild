from __future__ import annotations

from datetime import datetime
from decimal import Decimal
from pathlib import Path
from typing import Any

import pytest

from sqlbuild.adapter.contract.classes.statement_recorder import StatementRecorder
from sqlbuild.adapter.contract.models import (
    ColumnInfo,
    CursorValue,
    QueryResult,
    ReplacementKey,
    RowDiffColumnResult,
    RowDiffResult,
    RowDiffSampleCell,
    RowDiffSampleRow,
    RowDiffTolerance,
    RowDiffTolerances,
    SchemaDiffResult,
)
from sqlbuild.adapter.contract.types import CursorKind, TablePromotionMode
from sqlbuild.adapters.postgres.classes.postgres_adapter import PostgresAdapter
from sqlbuild.executor.run.models import ModelExecutionResult
from tests.integration.src.sqlbuild.adapters.postgres._test_types import (
    PostgresBuildFlowTestCase,
    PostgresDeleteInsertTestCase,
    PostgresFailedMergeTestCase,
    PostgresMergeTestCase,
    PostgresQueryTestCase,
    PostgresRebuiltRowsTestCase,
    PostgresRowDiffErrorTestCase,
    PostgresRowDiffSampleTestCase,
    PostgresRowDiffTestCase,
    PostgresSchemaDiffTestCase,
    PostgresSchemaIntrospectionTestCase,
    PostgresSeedTestCase,
)
from tests.integration.src.sqlbuild.adapters.postgres.helpers import (
    build_statement_recorder,
    fetch_rows,
    qualified_name,
    write_seed_file,
)
from tests.integration.src.sqlbuild.executor.run.helpers import run_table_model


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresSchemaIntrospectionTestCase(
            description="describes columns in ordinal position order",
            table_name="orders",
            ddl="CREATE TABLE {target} (id INTEGER, total NUMERIC(10,2), created_at TIMESTAMP)",
            expected_columns=(
                ColumnInfo(name="id", type="integer"),
                ColumnInfo(name="total", type="numeric"),
                ColumnInfo(name="created_at", type="timestamp without time zone"),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_table_when_describing_then_postgres_returns_columns_in_order(
    test_case: PostgresSchemaIntrospectionTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
) -> None:
    target: str = qualified_name(schema=postgres_schema, name=test_case.table_name)
    adapter.execute(connection=connection, sql=test_case.ddl.format(target=target))

    columns: tuple[ColumnInfo, ...] = adapter.describe_relation(
        connection=connection, relation=target
    )

    assert columns == test_case.expected_columns


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresQueryTestCase(
            description="returns inline query result with column names and rows",
            sql="SELECT 1 AS id, 'hello' AS name",
            expected_result=QueryResult(
                columns=("id", "name"),
                rows=((1, "hello"),),
                column_types=("int4", "text"),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_sql_when_querying_then_postgres_returns_named_rows(
    test_case: PostgresQueryTestCase,
    adapter: PostgresAdapter,
    connection: Any,
) -> None:
    result: QueryResult = adapter.query(connection=connection, sql=test_case.sql, limit=None)

    assert result == test_case.expected_result


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresBuildFlowTestCase(
            description="creates table from query and promotes via atomic swap",
            table_name="fact_orders",
            source_sql="SELECT generate_series AS id FROM generate_series(1, 5)",
            expected_row_count=5,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_model_sql_when_building_then_postgres_creates_and_promotes_table(
    test_case: PostgresBuildFlowTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
) -> None:
    recorder: StatementRecorder = build_statement_recorder()
    target: str = qualified_name(schema=postgres_schema, name=test_case.table_name)
    staging: str = qualified_name(schema=postgres_schema, name=f"{test_case.table_name}__staging")

    adapter.create_table_as(
        connection=connection,
        destination=staging,
        sql=test_case.source_sql,
        statement_recorder=recorder,
    )
    adapter.create_table_as(
        connection=connection,
        destination=target,
        sql=f"SELECT * FROM {staging}",
        statement_recorder=recorder,
    )
    adapter.swap(connection=connection, left=target, right=staging, statement_recorder=recorder)

    rows: tuple[tuple[object, ...], ...] = fetch_rows(
        adapter=adapter, connection=connection, sql=f"SELECT COUNT(*) FROM {target}"
    )
    assert rows[0][0] == test_case.expected_row_count


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresMergeTestCase(
            description="upserts rows without requiring a database unique constraint",
            table_name="customers",
            initial_sql="SELECT 1 AS id, 'Alice' AS name",
            merge_sql="SELECT 1 AS id, 'Alice Updated' AS name UNION ALL SELECT 2, 'Bob'",
            unique_key=("id",),
            expected_rows=((1, "Alice Updated"), (2, "Bob")),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_merge_sql_when_merging_then_postgres_upserts_without_constraint(
    test_case: PostgresMergeTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
) -> None:
    recorder: StatementRecorder = build_statement_recorder()
    target: str = qualified_name(schema=postgres_schema, name=test_case.table_name)
    adapter.execute(
        connection=connection,
        sql=f"CREATE TABLE {target} (id INTEGER, name VARCHAR)",
    )
    adapter.execute(connection=connection, sql=f"INSERT INTO {target} {test_case.initial_sql}")

    adapter.merge(
        connection=connection,
        destination=target,
        sql=test_case.merge_sql,
        unique_key=test_case.unique_key,
        statement_recorder=recorder,
    )

    rows: tuple[tuple[object, ...], ...] = fetch_rows(
        adapter=adapter,
        connection=connection,
        sql=f"SELECT id, name FROM {target} ORDER BY id",
    )
    assert rows == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresFailedMergeTestCase(
            description=(
                "a later update and an earlier new row: the update rolls back with the insert, "
                "so the cursor maximum stays where the retry's window starts"
            ),
            initial_sql=(
                "SELECT 1 AS customer_id, 'ann' AS name, TIMESTAMP '2026-12-01 10:00' AS updated_at "
                "UNION ALL SELECT 2, 'bob', TIMESTAMP '2026-12-01 10:05'"
            ),
            merge_sql=(
                "SELECT 1 AS customer_id, 'ann2' AS name, "
                "TIMESTAMP '2026-12-01 12:00' AS updated_at "
                "UNION ALL SELECT 3, NULL, TIMESTAMP '2026-12-01 11:00'"
            ),
            expected_rows=(
                (1, "ann", datetime(2026, 12, 1, 10, 0)),
                (2, "bob", datetime(2026, 12, 1, 10, 5)),
            ),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_a_merge_whose_insert_fails_when_merging_then_postgres_keeps_the_target_unchanged(
    test_case: PostgresFailedMergeTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
) -> None:
    target: str = qualified_name(schema=postgres_schema, name="customers_latest")
    adapter.execute(
        connection=connection,
        sql=(
            f"CREATE TABLE {target} "
            "(customer_id INTEGER, name VARCHAR NOT NULL, updated_at TIMESTAMP)"
        ),
    )
    adapter.execute(connection=connection, sql=f"INSERT INTO {target} {test_case.initial_sql}")

    with pytest.raises(Exception, match="null value"):
        adapter.merge(
            connection=connection,
            destination=target,
            sql=test_case.merge_sql,
            unique_key=("customer_id",),
            statement_recorder=build_statement_recorder(),
        )

    rows: tuple[tuple[object, ...], ...] = fetch_rows(
        adapter=adapter,
        connection=connection,
        sql=f"SELECT customer_id, name, updated_at FROM {target} ORDER BY customer_id",
    )
    assert rows == test_case.expected_rows, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresDeleteInsertTestCase(
            description="replaces the rows whose composite key has a NULL part, and only those",
            initial_sql=(
                "SELECT 'us' AS region, NULL::INTEGER AS id, 100 AS amount "
                "UNION ALL SELECT 'eu', NULL, 200 UNION ALL SELECT 'us', 1, 300 "
                "UNION ALL SELECT NULL, NULL, 400"
            ),
            delete_insert_sql=(
                "SELECT 'us' AS region, NULL::INTEGER AS id, 999 AS amount "
                "UNION ALL SELECT 'us', 1, 301"
            ),
            unique_key=("region", "id"),
            expected_rows=(("eu", None, 200), ("us", 1, 301), ("us", None, 999), (None, None, 400)),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_null_key_parts_when_delete_inserting_then_postgres_replaces_matching_rows(
    test_case: PostgresDeleteInsertTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
) -> None:
    target: str = qualified_name(schema=postgres_schema, name="regional_orders")
    adapter.execute(
        connection=connection,
        sql=f"CREATE TABLE {target} (region VARCHAR, id INTEGER, amount INTEGER)",
    )
    adapter.execute(connection=connection, sql=f"INSERT INTO {target} {test_case.initial_sql}")

    adapter.delete_insert(
        connection=connection,
        destination=target,
        sql=test_case.delete_insert_sql,
        statement_recorder=build_statement_recorder(),
        key=ReplacementKey(columns=test_case.unique_key),
    )

    rows: tuple[tuple[object, ...], ...] = fetch_rows(
        adapter=adapter,
        connection=connection,
        sql=f"SELECT region, id, amount FROM {target} ORDER BY region, id, amount",
    )
    assert rows == test_case.expected_rows, test_case.description


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRowDiffTestCase(
            description="detects one mismatched row between left and right",
            left_sql="SELECT 1 AS id, 100 AS amount UNION ALL SELECT 2, 200",
            right_sql="SELECT 1 AS id, 100 AS amount UNION ALL SELECT 2, 999",
            unique_key=("id",),
            expected_result=RowDiffResult(
                left_count=2,
                right_count=2,
                joined_count=2,
                equal_count=1,
                unequal_count=1,
                left_only_count=0,
                right_only_count=0,
                column_results=(RowDiffColumnResult(name="amount", mismatched_count=1),),
            ),
        ),
        PostgresRowDiffTestCase(
            description="counts equal rows for identical tables",
            left_sql="SELECT 1 AS id, 10 AS amount",
            right_sql="SELECT 1 AS id, 10 AS amount",
            unique_key=("id",),
            expected_result=RowDiffResult(
                left_count=1,
                right_count=1,
                joined_count=1,
                equal_count=1,
                unequal_count=0,
                left_only_count=0,
                right_only_count=0,
                column_results=(RowDiffColumnResult(name="amount", mismatched_count=0),),
            ),
        ),
        PostgresRowDiffTestCase(
            description="detects equal unequal and side-only rows across three rows",
            left_sql=("SELECT 1 AS id, 'a' AS val UNION ALL SELECT 2, 'b' UNION ALL SELECT 3, 'c'"),
            right_sql=(
                "SELECT 1 AS id, 'a' AS val UNION ALL SELECT 2, 'x' UNION ALL SELECT 4, 'd'"
            ),
            unique_key=("id",),
            expected_result=RowDiffResult(
                left_count=3,
                right_count=3,
                joined_count=4,
                equal_count=1,
                unequal_count=1,
                left_only_count=1,
                right_only_count=1,
                column_results=(RowDiffColumnResult(name="val", mismatched_count=1),),
            ),
        ),
        PostgresRowDiffTestCase(
            description="excludes columns from comparison",
            left_sql="SELECT 1 AS id, 'a' AS val, 'ignore1' AS extra",
            right_sql="SELECT 1 AS id, 'a' AS val, 'ignore2' AS extra",
            unique_key=("id",),
            excluded_columns=("extra",),
            expected_result=RowDiffResult(
                left_count=1,
                right_count=1,
                joined_count=1,
                equal_count=1,
                unequal_count=0,
                left_only_count=0,
                right_only_count=0,
                column_results=(RowDiffColumnResult(name="val", mismatched_count=0),),
            ),
        ),
        PostgresRowDiffTestCase(
            description="treats values within absolute tolerance as equal",
            left_sql="SELECT 1 AS id, CAST(100.00 AS NUMERIC) AS amount",
            right_sql="SELECT 1 AS id, CAST(100.005 AS NUMERIC) AS amount",
            unique_key=("id",),
            tolerances=RowDiffTolerances(
                by_column={"amount": RowDiffTolerance(absolute=Decimal("0.01"))},
            ),
            expected_result=RowDiffResult(
                left_count=1,
                right_count=1,
                joined_count=1,
                equal_count=1,
                unequal_count=0,
                left_only_count=0,
                right_only_count=0,
                column_results=(
                    RowDiffColumnResult(
                        name="amount",
                        mismatched_count=0,
                        tolerance=RowDiffTolerance(absolute=Decimal("0.01")),
                    ),
                ),
            ),
        ),
        PostgresRowDiffTestCase(
            description="reports numeric difference outside absolute tolerance",
            left_sql="SELECT 1 AS id, CAST(100.00 AS NUMERIC) AS amount",
            right_sql="SELECT 1 AS id, CAST(100.02 AS NUMERIC) AS amount",
            unique_key=("id",),
            tolerances=RowDiffTolerances(
                by_column={"amount": RowDiffTolerance(absolute=Decimal("0.01"))},
            ),
            expected_result=RowDiffResult(
                left_count=1,
                right_count=1,
                joined_count=1,
                equal_count=0,
                unequal_count=1,
                left_only_count=0,
                right_only_count=0,
                column_results=(
                    RowDiffColumnResult(
                        name="amount",
                        mismatched_count=1,
                        tolerance=RowDiffTolerance(absolute=Decimal("0.01")),
                    ),
                ),
            ),
        ),
        PostgresRowDiffTestCase(
            description="filters rows by integer cursor bounds",
            left_sql=("SELECT 1 AS id, 'a' AS val UNION ALL SELECT 2, 'b' UNION ALL SELECT 3, 'c'"),
            right_sql=(
                "SELECT 1 AS id, 'a' AS val UNION ALL SELECT 2, 'b' UNION ALL SELECT 3, 'c'"
            ),
            unique_key=("id",),
            cursor_column="id",
            start_cursor=CursorValue(kind=CursorKind.INTEGER, value=2),
            end_cursor=CursorValue(kind=CursorKind.INTEGER, value=3),
            expected_result=RowDiffResult(
                left_count=1,
                right_count=1,
                joined_count=1,
                equal_count=1,
                unequal_count=0,
                left_only_count=0,
                right_only_count=0,
                column_results=(RowDiffColumnResult(name="val", mismatched_count=0),),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_two_relations_when_diffing_rows_then_postgres_returns_diff_counts(
    test_case: PostgresRowDiffTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
) -> None:
    left: str = qualified_name(schema=postgres_schema, name="left_rel")
    right: str = qualified_name(schema=postgres_schema, name="right_rel")
    adapter.execute(connection=connection, sql=f"CREATE TABLE {left} AS {test_case.left_sql}")
    adapter.execute(connection=connection, sql=f"CREATE TABLE {right} AS {test_case.right_sql}")

    result: RowDiffResult = adapter.diff_rows(
        connection=connection,
        left=left,
        right=right,
        unique_key=test_case.unique_key,
        excluded_columns=test_case.excluded_columns,
        tolerances=test_case.tolerances,
        cursor_column=test_case.cursor_column,
        start_cursor=test_case.start_cursor,
        end_cursor=test_case.end_cursor,
    )

    assert result == test_case.expected_result


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRowDiffErrorTestCase(
            description="rejects duplicate unique key in left relation",
            left_sql="SELECT 1 AS id, 'a' AS val UNION ALL SELECT 1, 'b'",
            right_sql="SELECT 1 AS id, 'a' AS val",
            unique_key=("id",),
            expected_error_fragment="left relation contains duplicate unique_key values",
        ),
        PostgresRowDiffErrorTestCase(
            description="rejects duplicate unique key in right relation",
            left_sql="SELECT 1 AS id, 'a' AS val",
            right_sql="SELECT 1 AS id, 'a' AS val UNION ALL SELECT 1, 'b'",
            unique_key=("id",),
            expected_error_fragment="right relation contains duplicate unique_key values",
        ),
        PostgresRowDiffErrorTestCase(
            description="rejects tolerance for non-numeric column",
            left_sql="SELECT 1 AS id, 'a' AS status",
            right_sql="SELECT 1 AS id, 'b' AS status",
            unique_key=("id",),
            tolerances=RowDiffTolerances(
                by_column={"status": RowDiffTolerance(absolute=Decimal("1"))},
            ),
            expected_error_fragment="row diff tolerance for non-numeric column 'status' is invalid",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_diff_when_diffing_rows_then_postgres_raises_clear_error(
    test_case: PostgresRowDiffErrorTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
) -> None:
    left: str = qualified_name(schema=postgres_schema, name="left_rel")
    right: str = qualified_name(schema=postgres_schema, name="right_rel")
    adapter.execute(connection=connection, sql=f"CREATE TABLE {left} AS {test_case.left_sql}")
    adapter.execute(connection=connection, sql=f"CREATE TABLE {right} AS {test_case.right_sql}")

    with pytest.raises(ValueError, match=test_case.expected_error_fragment):
        adapter.diff_rows(
            connection=connection,
            left=left,
            right=right,
            unique_key=test_case.unique_key,
            tolerances=test_case.tolerances,
        )


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRowDiffSampleTestCase(
            description="samples the mismatched row with left and right values",
            left_sql="SELECT 1 AS id, 100 AS amount",
            right_sql="SELECT 1 AS id, 999 AS amount",
            unique_key=("id",),
            expected_unequal_rows=(
                RowDiffSampleRow(
                    key_values=(("id", 1),),
                    changed_cells=(
                        RowDiffSampleCell(name="amount", left_value=100, right_value=999),
                    ),
                ),
            ),
        ),
        PostgresRowDiffSampleTestCase(
            description="samples changed values for multiple mismatched rows",
            left_sql=("SELECT 1 AS id, 'a' AS val UNION ALL SELECT 2 AS id, 'b' AS val"),
            right_sql=("SELECT 1 AS id, 'x' AS val UNION ALL SELECT 2 AS id, 'b' AS val"),
            unique_key=("id",),
            expected_unequal_rows=(
                RowDiffSampleRow(
                    key_values=(("id", 1),),
                    changed_cells=(RowDiffSampleCell(name="val", left_value="a", right_value="x"),),
                ),
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_mismatched_rows_when_sampling_then_postgres_returns_changed_cells(
    test_case: PostgresRowDiffSampleTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
) -> None:
    left: str = qualified_name(schema=postgres_schema, name="left_rel")
    right: str = qualified_name(schema=postgres_schema, name="right_rel")
    adapter.execute(connection=connection, sql=f"CREATE TABLE {left} AS {test_case.left_sql}")
    adapter.execute(connection=connection, sql=f"CREATE TABLE {right} AS {test_case.right_sql}")

    samples: tuple[RowDiffSampleRow, ...] = adapter.sample_unequal_rows(
        connection=connection,
        left=left,
        right=right,
        unique_key=test_case.unique_key,
    )

    assert len(samples) == len(test_case.expected_unequal_rows)
    for sample, expected in zip(samples, test_case.expected_unequal_rows, strict=True):
        assert sample.key_values == expected.key_values
        assert sample.changed_cells == expected.changed_cells


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRowDiffSampleTestCase(
            description="returns left-only key samples",
            left_sql=("SELECT 1 AS id, 'a' AS val UNION ALL SELECT 2 AS id, 'b' AS val"),
            right_sql=("SELECT 2 AS id, 'b' AS val UNION ALL SELECT 3 AS id, 'c' AS val"),
            unique_key=("id",),
            side="left",
            expected_side_only_rows=((("id", 1),),),
        ),
        PostgresRowDiffSampleTestCase(
            description="returns right-only key samples",
            left_sql=("SELECT 1 AS id, 'a' AS val UNION ALL SELECT 2 AS id, 'b' AS val"),
            right_sql=("SELECT 2 AS id, 'b' AS val UNION ALL SELECT 3 AS id, 'c' AS val"),
            unique_key=("id",),
            side="right",
            expected_side_only_rows=((("id", 3),),),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_side_only_rows_when_sampling_then_postgres_returns_key_values(
    test_case: PostgresRowDiffSampleTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
) -> None:
    left: str = qualified_name(schema=postgres_schema, name="left_rel")
    right: str = qualified_name(schema=postgres_schema, name="right_rel")
    adapter.execute(connection=connection, sql=f"CREATE TABLE {left} AS {test_case.left_sql}")
    adapter.execute(connection=connection, sql=f"CREATE TABLE {right} AS {test_case.right_sql}")

    side_only: tuple[tuple[tuple[str, object], ...], ...] = adapter.sample_side_only_rows(
        connection=connection,
        left=left,
        right=right,
        unique_key=test_case.unique_key,
        side=test_case.side,
        limit=5,
    )

    assert side_only == test_case.expected_side_only_rows


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresSchemaDiffTestCase(
            description="detects added and removed columns between two tables",
            left_ddl="CREATE TABLE {target} (id INTEGER, name VARCHAR)",
            right_ddl="CREATE TABLE {target} (id INTEGER, email VARCHAR)",
            expected_result=SchemaDiffResult(
                added_columns=(ColumnInfo(name="email", type="character varying"),),
                removed_columns=(ColumnInfo(name="name", type="character varying"),),
            ),
        ),
        PostgresSchemaDiffTestCase(
            description="detects added removed and type-changed columns",
            left_ddl="CREATE TABLE {target} (id INTEGER, status TEXT, old_col BOOLEAN)",
            right_ddl="CREATE TABLE {target} (id BIGINT, status TEXT, new_col DATE)",
            expected_result=SchemaDiffResult(
                added_columns=(ColumnInfo(name="new_col", type="date"),),
                removed_columns=(ColumnInfo(name="old_col", type="boolean"),),
                type_changed_columns=(
                    (
                        ColumnInfo(name="id", type="integer"),
                        ColumnInfo(name="id", type="bigint"),
                    ),
                ),
            ),
        ),
        PostgresSchemaDiffTestCase(
            description="ignores equivalent type aliases such as NUMERIC and DECIMAL",
            left_ddl="CREATE TABLE {target} (id INTEGER, amount NUMERIC(10,2))",
            right_ddl="CREATE TABLE {target} (id INT4, amount DECIMAL(10,2))",
            expected_result=SchemaDiffResult(),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_two_tables_when_diffing_schema_then_postgres_detects_column_changes(
    test_case: PostgresSchemaDiffTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
) -> None:
    left: str = qualified_name(schema=postgres_schema, name="left_rel")
    right: str = qualified_name(schema=postgres_schema, name="right_rel")
    adapter.execute(connection=connection, sql=test_case.left_ddl.format(target=left))
    adapter.execute(connection=connection, sql=test_case.right_ddl.format(target=right))

    result: SchemaDiffResult = adapter.diff_schema(connection=connection, left=left, right=right)

    assert result.added_columns == test_case.expected_result.added_columns
    assert result.removed_columns == test_case.expected_result.removed_columns
    assert result.type_changed_columns == test_case.expected_result.type_changed_columns


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresSeedTestCase(
            description="inserts all CSV rows into the target table",
            csv_text='id,name\n1,"Liege waffle"\n2,Stroopwafel\n',
            expected_rows=((1, "Liege waffle"), (2, "Stroopwafel")),
        )
    ],
    ids=lambda case: case.description,
)
def test_given_seed_csv_when_loading_then_postgres_inserts_all_rows(
    test_case: PostgresSeedTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
    tmp_path: Path,
) -> None:
    target: str = qualified_name(schema=postgres_schema, name="waffle_types")
    seed_file: Path = write_seed_file(
        tmp_path=tmp_path,
        filename="waffle_types.csv",
        contents=test_case.csv_text,
    )

    adapter.load_seed(
        connection=connection,
        destination=target,
        file_path=seed_file,
        columns=(
            ColumnInfo(name="id", type="INTEGER"),
            ColumnInfo(name="name", type="VARCHAR"),
        ),
        statement_recorder=build_statement_recorder(),
    )

    rows: tuple[tuple[object, ...], ...] = fetch_rows(
        adapter=adapter,
        connection=connection,
        sql=f"SELECT id, name FROM {target} ORDER BY id",
    )
    assert rows == test_case.expected_rows


@pytest.mark.parametrize(
    "test_case",
    [
        PostgresRebuiltRowsTestCase(
            "a staged rebuild reports the rows CREATE TABLE AS wrote",
            (),
            "SELECT g AS id FROM generate_series(1, 7) AS g",
            TablePromotionMode.STAGED,
            (),
            7,
        ),
        PostgresRebuiltRowsTestCase(
            "a staged rebuild whose types are enforced keeps its count",
            (),
            "SELECT g AS id FROM generate_series(1, 4) AS g",
            TablePromotionMode.STAGED,
            (("id", "BIGINT"),),
            4,
        ),
        PostgresRebuiltRowsTestCase(
            "an immediate rebuild of no rows reports zero",
            (),
            "SELECT 1 AS id WHERE FALSE",
            TablePromotionMode.IMMEDIATE,
            (),
            0,
        ),
        PostgresRebuiltRowsTestCase(
            "a rebuild over an existing table reports the new rows, not the old",
            ("CREATE TABLE {schema}.orders AS SELECT 1 AS id UNION ALL SELECT 2",),
            "SELECT g AS id FROM generate_series(1, 5) AS g",
            TablePromotionMode.STAGED,
            (),
            5,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_rebuilt_table_when_executing_then_postgres_reports_the_rows_its_driver_counted(
    test_case: PostgresRebuiltRowsTestCase,
    adapter: PostgresAdapter,
    connection: Any,
    postgres_schema: str,
) -> None:
    result: ModelExecutionResult = run_table_model(
        adapter=adapter,
        connection=connection,
        setup_sql=tuple(sql.format(schema=postgres_schema) for sql in test_case.setup_sql),
        model_sql=test_case.model_sql,
        target_schema=postgres_schema,
        promotion_mode=test_case.promotion_mode,
        declared_columns=test_case.declared_columns,
    )

    assert result.table_rows == test_case.expected_table_rows
