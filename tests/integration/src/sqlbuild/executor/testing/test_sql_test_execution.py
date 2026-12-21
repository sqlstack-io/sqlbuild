"""Integration tests for SQL unit test execution."""

from __future__ import annotations

from dataclasses import replace
from typing import Any

import pytest

from sqlbuild._native import (
    ChainStep,
    SqlTestPlanEntry,
    render_sql_test_comparison_sql,
    render_sql_test_difference_sample_sql,
)
from sqlbuild.adapter.contract.types import StatementSizeLimit
from sqlbuild.adapters.duckdb.classes.duckdb_adapter import DuckDbAdapter
from sqlbuild.adapters.sqlserver.classes.sqlserver_adapter import SqlServerAdapter
from sqlbuild.executor.testing.main._execute import execute_sql_test
from sqlbuild.executor.testing.models import (
    SqlTestColumnDifference,
    SqlTestExecutionResult,
    StepResult,
)
from sqlbuild.executor.testing.types import SqlTestDifferenceDirection, SqlTestOutcome
from tests.integration.src.sqlbuild.executor.testing._test_types import (
    EngineInternalErrorTestCase,
    ExpectedBooleanTestCase,
    LaterStepStorageTestCase,
    OutputStorageTestCase,
    SqlTestComparisonSqlTestCase,
    SqlTestDiagnosticsTestCase,
    SqlTestDifferenceSqlTestCase,
    SqlTestExecutionTestCase,
)
from tests.integration.src.sqlbuild.executor.testing.helpers import (
    build_sql_test_plan_entry,
    run_sql_test,
    verify_test_result,
)


class TinySqlLimitDuckDbAdapter(DuckDbAdapter):
    def max_statement_size(self) -> StatementSizeLimit | None:
        return (80, "bytes")


class FailingDifferenceSampleDuckDbAdapter(DuckDbAdapter):
    def execute(self, *, connection: Any, sql: str) -> Any:
        if "__sqlbuild_difference" in sql:
            raise RuntimeError("controlled difference sampling failure")
        return super().execute(connection=connection, sql=sql)


class StorageFailingDuckDbAdapter(DuckDbAdapter):
    """Fails to store a test output; with ``output_fails`` the output query itself errors.

    The output query failing while inline comparisons pass is how a warehouse that prunes
    unread columns behaves when a fixture breaks a column the expected rows leave out.
    """

    def __init__(self, *, error: str, output_fails: bool) -> None:
        super().__init__()
        self._error: str = error
        self._output_fails: bool = output_fails
        self._outputs: set[str] = set()

    def create_sql_test_output(self, *, connection: Any, sql: str, name: str) -> str | None:
        self._outputs.add(sql)
        raise RuntimeError(self._error)

    def execute(self, *, connection: Any, sql: str) -> Any:
        if self._output_fails and sql in self._outputs:
            raise RuntimeError(self._error)
        return super().execute(connection=connection, sql=sql)


class SecondStorageFailingDuckDbAdapter(DuckDbAdapter):
    """Stores the first test output and refuses every later one, as a session at its limit may."""

    def __init__(self) -> None:
        super().__init__()
        self._stored: int = 0

    def create_sql_test_output(self, *, connection: Any, sql: str, name: str) -> str | None:
        self._stored += 1
        if self._stored > 1:
            raise RuntimeError("no more temporary tables in this session")
        return super().create_sql_test_output(connection=connection, sql=sql, name=name)


class InternalException(Exception):
    """Stands in for DuckDB's engine assertion error, which the adapter matches by class name."""


class InternalErrorOnStoreDuckDbAdapter(DuckDbAdapter):
    """With ``fail``, the bare output query hits an engine assertion error; comparisons do not."""

    def __init__(self, *, fail: bool) -> None:
        super().__init__()
        self._fail: bool = fail
        self._outputs: set[str] = set()

    def create_sql_test_output(self, *, connection: Any, sql: str, name: str) -> str | None:
        self._outputs.add(sql)
        return super().create_sql_test_output(connection=connection, sql=sql, name=name)

    def execute(self, *, connection: Any, sql: str) -> Any:
        stored: bool = sql.startswith("CREATE TEMPORARY TABLE")
        if self._fail and (stored or sql in self._outputs):
            raise InternalException('INTERNAL Error: Failed to bind column reference ""')
        return super().execute(connection=connection, sql=sql)


class DescriptionlessDifferenceSampleDuckDbAdapter(DuckDbAdapter):
    def execute(self, *, connection: Any, sql: str) -> Any:
        if "__sqlbuild_difference" in sql:
            return object()
        return super().execute(connection=connection, sql=sql)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlTestComparisonSqlTestCase(
            description="uses readable sanitized model names for comparison ctes",
            chain_steps=(
                (
                    "stg-orders",
                    "SELECT 1 AS id",
                    "SELECT 1 AS id",
                ),
                (
                    "1 fact.orders",
                    "SELECT 1 AS id",
                    "SELECT 1 AS id",
                ),
            ),
            expected_fragments=(
                "__actual__stg_orders AS (",
                "__expected__stg_orders AS (",
                "__actual__model_1_fact_orders AS (",
                "__expected__model_1_fact_orders AS (",
            ),
            unexpected_fragments=(
                "__actual_0",
                "__expected_0",
            ),
        ),
        SqlTestComparisonSqlTestCase(
            description="adds suffixes when sanitized model names collide",
            chain_steps=(
                (
                    "orders-v1",
                    "SELECT 1 AS id",
                    "SELECT 1 AS id",
                ),
                (
                    "orders.v1",
                    "SELECT 1 AS id",
                    "SELECT 1 AS id",
                ),
            ),
            expected_fragments=(
                "__actual__orders_v1 AS (",
                "__expected__orders_v1 AS (",
                "__actual__orders_v1_2 AS (",
                "__expected__orders_v1_2 AS (",
            ),
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_sql_test_chain_when_building_comparison_sql_then_uses_readable_ctes(
    test_case: SqlTestComparisonSqlTestCase,
) -> None:
    comparison_sql: str = render_sql_test_comparison_sql(
        (
            build_sql_test_plan_entry(
                name="test_model",
                chain_steps=test_case.chain_steps,
            ),
        )
    )[0]

    expected_fragment: str
    for expected_fragment in test_case.expected_fragments:
        assert expected_fragment in comparison_sql
    unexpected_fragment: str
    for unexpected_fragment in test_case.unexpected_fragments:
        assert unexpected_fragment not in comparison_sql


@pytest.mark.parametrize(
    "test_case",
    [ExpectedBooleanTestCase(description="trailing comments remain valid", expected_result=True)],
    ids=lambda case: case.description,
)
def test_given_actual_sql_ending_in_line_comment_when_executing_then_delimiters_remain_valid(
    adapter: DuckDbAdapter,
    connection: Any,
    test_case: ExpectedBooleanTestCase,
) -> None:
    entry: SqlTestPlanEntry = build_sql_test_plan_entry(
        name="trailing_comment",
        chain_steps=(("orders", "SELECT 1 AS id -- keep orders", "SELECT 1 AS id"),),
    )

    result: SqlTestExecutionResult = execute_sql_test(
        test_entry=entry,
        adapter=adapter,
        connection=connection,
    )

    assert (result.outcome == SqlTestOutcome.PASS) is test_case.expected_result


@pytest.mark.parametrize(
    "test_case",
    [
        ExpectedBooleanTestCase(
            description="conflicting preanalyzed CTEs retain step inputs",
            expected_result=True,
        )
    ],
    ids=lambda case: case.description,
)
def test_given_conflicting_preanalyzed_ctes_when_executing_then_each_step_uses_its_definition(
    adapter: DuckDbAdapter,
    connection: Any,
    test_case: ExpectedBooleanTestCase,
) -> None:
    entry: SqlTestPlanEntry = replace(
        build_sql_test_plan_entry(name="conflicting_ctes", chain_steps=()),
        chain=(
            ChainStep(
                model_name="orders",
                resolved_sql=(
                    "WITH __source__products AS (SELECT 2 AS id) SELECT id FROM __source__products"
                ),
                expected_cte_sql="SELECT 2 AS id",
                lifted_ctes=(("__source__products", "SELECT 2 AS id"),),
                comparison_body_sql="SELECT id FROM __source__products",
            ),
            ChainStep(
                model_name="products",
                resolved_sql=(
                    "WITH __source__products AS (SELECT 1 AS id) SELECT id FROM __source__products"
                ),
                expected_cte_sql="SELECT 1 AS id",
                lifted_ctes=(("__source__products", "SELECT 1 AS id"),),
                comparison_body_sql="SELECT id FROM __source__products",
            ),
        ),
    )

    result: SqlTestExecutionResult = execute_sql_test(
        test_entry=entry,
        adapter=adapter,
        connection=connection,
    )
    (native_sql,) = tuple(
        render_sql_test_comparison_sql(
            (entry,),
            set_difference_operator=adapter.render_set_difference_operator(),
            sql_analysis_dialect=adapter.sql_analysis_dialect(),
        )
    )
    native_rows: list[tuple[object, ...]] = connection.execute(native_sql).fetchall()

    assert result.outcome == SqlTestOutcome.PASS
    assert all(row[-2:] == (0, 0) for row in native_rows) is test_case.expected_result


@pytest.mark.parametrize(
    "test_case",
    (
        SqlTestDifferenceSqlTestCase(
            description="sqlserver uses TOP for bounded samples",
            dialect="tsql",
            expected_fragment="SELECT TOP 3",
            unexpected_fragment="LIMIT 3",
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_sqlserver_dialect_when_building_sample_sql_then_uses_bounded_top_query(
    test_case: SqlTestDifferenceSqlTestCase,
) -> None:
    entry: SqlTestPlanEntry = build_sql_test_plan_entry(
        name="test_model",
        chain_steps=(("orders", "SELECT 2 AS id", "SELECT 1 AS id"),),
    )

    dialect: str | None = SqlServerAdapter().sql_analysis_dialect()
    assert dialect == test_case.dialect
    sample_sql: str = render_sql_test_difference_sample_sql(
        test_entry=entry,
        step=entry.chain[0],
        direction=SqlTestDifferenceDirection.UNEXPECTED,
        sample_limit=3,
        sql_analysis_dialect=dialect,
    )

    assert test_case.expected_fragment in sample_sql
    assert test_case.unexpected_fragment not in sample_sql


@pytest.mark.parametrize(
    "test_case",
    [
        SqlTestExecutionTestCase(
            description="single step passes when actual matches expected",
            chain_steps=(
                (
                    "stg_orders",
                    "SELECT 1 AS id, 'alice' AS name",
                    "SELECT 1 AS id, 'alice' AS name",
                ),
            ),
            expected_outcome=SqlTestOutcome.PASS,
            expected_step_count=1,
        ),
        SqlTestExecutionTestCase(
            description="multi-step chain passes when all steps match",
            chain_steps=(
                (
                    "stg_orders",
                    "SELECT 1 AS id, 'alice' AS name",
                    "SELECT 1 AS id, 'alice' AS name",
                ),
                (
                    "dim_customers",
                    "SELECT 1 AS id, 'alice' AS name UNION ALL SELECT 2 AS id, 'bob' AS name",
                    "SELECT 1 AS id, 'alice' AS name UNION ALL SELECT 2 AS id, 'bob' AS name",
                ),
            ),
            expected_outcome=SqlTestOutcome.PASS,
            expected_step_count=2,
        ),
        SqlTestExecutionTestCase(
            description="multiple rows pass when all match",
            chain_steps=(
                (
                    "fact_events",
                    "SELECT 1 AS id UNION ALL SELECT 2 AS id UNION ALL SELECT 3 AS id",
                    "SELECT 1 AS id UNION ALL SELECT 2 AS id UNION ALL SELECT 3 AS id",
                ),
            ),
            expected_outcome=SqlTestOutcome.PASS,
            expected_step_count=1,
        ),
        SqlTestExecutionTestCase(
            description="empty results pass when both return zero rows",
            chain_steps=(
                (
                    "stg_orders",
                    "SELECT 1 AS id WHERE FALSE",
                    "SELECT 1 AS id WHERE FALSE",
                ),
            ),
            expected_outcome=SqlTestOutcome.PASS,
            expected_step_count=1,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_matching_sql_when_executing_test_then_passes(
    test_case: SqlTestExecutionTestCase,
    adapter: DuckDbAdapter,
    connection: Any,
) -> None:
    result: SqlTestExecutionResult = run_sql_test(
        test_case=test_case, adapter=adapter, connection=connection
    )

    assert result.outcome == test_case.expected_outcome
    verify_test_result(result=result, test_case=test_case)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlTestExecutionTestCase(
            description="single step fails when rows differ",
            chain_steps=(
                (
                    "stg_orders",
                    "SELECT 1 AS id, 'alice' AS name",
                    "SELECT 1 AS id, 'bob' AS name",
                ),
            ),
            expected_outcome=SqlTestOutcome.FAIL,
            expected_step_count=1,
            expected_failed_models=("stg_orders",),
            expected_error_fragment="stg_orders",
        ),
        SqlTestExecutionTestCase(
            description="fails when actual has extra rows",
            chain_steps=(
                (
                    "stg_orders",
                    "SELECT 1 AS id UNION ALL SELECT 2 AS id",
                    "SELECT 1 AS id",
                ),
            ),
            expected_outcome=SqlTestOutcome.FAIL,
            expected_step_count=1,
            expected_failed_models=("stg_orders",),
        ),
        SqlTestExecutionTestCase(
            description="fails when actual is missing rows",
            chain_steps=(
                (
                    "stg_orders",
                    "SELECT 1 AS id",
                    "SELECT 1 AS id UNION ALL SELECT 2 AS id",
                ),
            ),
            expected_outcome=SqlTestOutcome.FAIL,
            expected_step_count=1,
            expected_failed_models=("stg_orders",),
        ),
        SqlTestExecutionTestCase(
            description="multi-step chain with second step failing",
            chain_steps=(
                (
                    "stg_orders",
                    "SELECT 1 AS id, 'alice' AS name",
                    "SELECT 1 AS id, 'alice' AS name",
                ),
                (
                    "dim_customers",
                    "SELECT 1 AS id, 'wrong' AS name",
                    "SELECT 1 AS id, 'right' AS name",
                ),
            ),
            expected_outcome=SqlTestOutcome.FAIL,
            expected_step_count=2,
            expected_failed_models=("dim_customers",),
            expected_error_fragment="dim_customers",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_mismatching_sql_when_executing_test_then_fails(
    test_case: SqlTestExecutionTestCase,
    adapter: DuckDbAdapter,
    connection: Any,
) -> None:
    result: SqlTestExecutionResult = run_sql_test(
        test_case=test_case, adapter=adapter, connection=connection
    )

    assert result.outcome == test_case.expected_outcome
    verify_test_result(result=result, test_case=test_case)


@pytest.mark.parametrize(
    "test_case",
    (
        SqlTestDiagnosticsTestCase(
            description="two-way differences are bounded redacted and truncated",
            chain_steps=(
                ("intermediate_orders", "SELECT 1 AS id", None),
                (
                    "orders",
                    " UNION ALL ".join(
                        f"SELECT {index} AS id, '{'x' * 160}{index}' AS detail, "
                        f"'actual-token-{index}' AS access_token"
                        for index in range(1, 5)
                    ),
                    " UNION ALL ".join(
                        f"SELECT {index} AS id, 'expected-{index}' AS detail, "
                        f"'expected-token-{index}' AS access_token"
                        for index in range(1, 5)
                    ),
                ),
            ),
            expected_actual_count=4,
            expected_expected_count=4,
            expected_unexpected_count=4,
            expected_missing_count=4,
            expected_sample_count=3,
            expect_redaction=True,
            expect_truncation=True,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_two_way_mismatch_when_executing_test_then_samples_are_bounded_and_redacted(
    test_case: SqlTestDiagnosticsTestCase,
    adapter: DuckDbAdapter,
    connection: Any,
) -> None:
    entry: SqlTestPlanEntry = build_sql_test_plan_entry(
        name="bounded_diagnostics",
        chain_steps=test_case.chain_steps,
    )

    result: SqlTestExecutionResult = execute_sql_test(
        test_entry=entry,
        adapter=adapter,
        connection=connection,
    )

    assert result.outcome == SqlTestOutcome.FAIL
    assert len(result.step_results) == 1
    assert result.step_results[0].model_name == "orders"
    step: StepResult = result.step_results[0]
    assert step.actual_row_count == test_case.expected_actual_count
    assert step.expected_row_count == test_case.expected_expected_count
    assert step.unexpected_row_count == test_case.expected_unexpected_count
    assert step.missing_row_count == test_case.expected_missing_count
    assert len(step.unexpected_samples) == test_case.expected_sample_count
    assert len(step.missing_samples) == test_case.expected_sample_count
    unexpected_values: dict[str, str] = dict(step.unexpected_samples[0].values)
    missing_values: dict[str, str] = dict(step.missing_samples[0].values)
    assert (unexpected_values["access_token"] == "[REDACTED]") == test_case.expect_redaction
    assert (missing_values["access_token"] == "[REDACTED]") == test_case.expect_redaction
    assert unexpected_values["detail"].endswith("...") == test_case.expect_truncation


@pytest.mark.parametrize(
    "test_case",
    (
        SqlTestDiagnosticsTestCase(
            description="one row each way aligns changed columns",
            chain_steps=(
                (
                    "orders",
                    "SELECT 1 AS id, 'actual' AS status",
                    "SELECT 1 AS id, 'expected' AS status",
                ),
            ),
            expected_actual_count=1,
            expected_expected_count=1,
            expected_unexpected_count=1,
            expected_missing_count=1,
            expected_sample_count=1,
            expected_column_differences=(("status", "actual", "expected"),),
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_one_row_each_way_when_executing_then_changed_columns_are_aligned(
    test_case: SqlTestDiagnosticsTestCase,
    adapter: DuckDbAdapter,
    connection: Any,
) -> None:
    entry: SqlTestPlanEntry = build_sql_test_plan_entry(
        name="aligned_diagnostics",
        chain_steps=test_case.chain_steps,
    )

    result: SqlTestExecutionResult = execute_sql_test(
        test_entry=entry,
        adapter=adapter,
        connection=connection,
    )

    assert result.outcome == SqlTestOutcome.FAIL
    assert len(result.step_results) == 1
    differences: tuple[SqlTestColumnDifference, ...] = result.step_results[0].column_differences
    assert (
        tuple((value.name, value.actual, value.expected) for value in differences)
        == test_case.expected_column_differences
    )


@pytest.mark.parametrize(
    "test_case",
    (
        SqlTestDiagnosticsTestCase(
            description="a row repeats more often than expected and another less often",
            chain_steps=(
                (
                    "orders",
                    "SELECT 1 AS id UNION ALL SELECT 2 AS id UNION ALL SELECT 2 AS id",
                    "SELECT 1 AS id UNION ALL SELECT 1 AS id UNION ALL SELECT 2 AS id",
                ),
            ),
            expected_actual_count=3,
            expected_expected_count=3,
            expected_unexpected_count=1,
            expected_missing_count=1,
            expected_sample_count=1,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_duplicate_counts_differ_when_executing_then_each_surplus_copy_differs(
    test_case: SqlTestDiagnosticsTestCase,
    adapter: DuckDbAdapter,
    connection: Any,
) -> None:
    entry: SqlTestPlanEntry = build_sql_test_plan_entry(
        name="duplicate_diagnostics",
        chain_steps=test_case.chain_steps,
    )

    result: SqlTestExecutionResult = execute_sql_test(
        test_entry=entry,
        adapter=adapter,
        connection=connection,
    )

    step: StepResult = result.step_results[0]
    assert result.outcome == SqlTestOutcome.FAIL
    assert step.actual_row_count == test_case.expected_actual_count
    assert step.expected_row_count == test_case.expected_expected_count
    assert step.unexpected_row_count == test_case.expected_unexpected_count
    assert step.missing_row_count == test_case.expected_missing_count
    assert len(step.unexpected_samples) == test_case.expected_sample_count
    assert len(step.missing_samples) == test_case.expected_sample_count


@pytest.mark.parametrize(
    "test_case",
    (
        SqlTestDiagnosticsTestCase(
            description="sampling failure preserves known comparison failure",
            chain_steps=(("orders", "SELECT 2 AS id", "SELECT 1 AS id"),),
            expected_actual_count=1,
            expected_expected_count=1,
            expected_unexpected_count=1,
            expected_missing_count=1,
            expected_sample_count=0,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_sample_query_failure_when_executing_then_comparison_failure_is_preserved(
    test_case: SqlTestDiagnosticsTestCase,
    connection: Any,
) -> None:
    entry: SqlTestPlanEntry = build_sql_test_plan_entry(
        name="sampling_failure",
        chain_steps=test_case.chain_steps,
    )

    result: SqlTestExecutionResult = execute_sql_test(
        test_entry=entry,
        adapter=FailingDifferenceSampleDuckDbAdapter(),
        connection=connection,
    )

    step: StepResult = result.step_results[0]
    assert result.outcome == SqlTestOutcome.FAIL
    assert step.outcome == SqlTestOutcome.FAIL
    assert step.actual_row_count == test_case.expected_actual_count
    assert step.expected_row_count == test_case.expected_expected_count
    assert step.unexpected_row_count == test_case.expected_unexpected_count
    assert step.missing_row_count == test_case.expected_missing_count
    assert len(step.unexpected_samples) == test_case.expected_sample_count
    assert len(step.missing_samples) == test_case.expected_sample_count


@pytest.mark.parametrize(
    "test_case",
    (
        SqlTestDiagnosticsTestCase(
            description="descriptionless sample cursor produces no empty records",
            chain_steps=(("orders", "SELECT 2 AS id", "SELECT 1 AS id"),),
            expected_actual_count=1,
            expected_expected_count=1,
            expected_unexpected_count=1,
            expected_missing_count=1,
            expected_sample_count=0,
        ),
    ),
    ids=lambda case: case.description,
)
def test_given_descriptionless_sample_cursor_when_executing_then_empty_records_are_omitted(
    test_case: SqlTestDiagnosticsTestCase,
    connection: Any,
) -> None:
    entry: SqlTestPlanEntry = build_sql_test_plan_entry(
        name="descriptionless_sampling",
        chain_steps=test_case.chain_steps,
    )

    result: SqlTestExecutionResult = execute_sql_test(
        test_entry=entry,
        adapter=DescriptionlessDifferenceSampleDuckDbAdapter(),
        connection=connection,
    )

    step: StepResult = result.step_results[0]
    assert result.outcome == SqlTestOutcome.FAIL
    assert step.actual_row_count == test_case.expected_actual_count
    assert step.expected_row_count == test_case.expected_expected_count
    assert step.unexpected_row_count == test_case.expected_unexpected_count
    assert step.missing_row_count == test_case.expected_missing_count
    assert len(step.unexpected_samples) == test_case.expected_sample_count
    assert len(step.missing_samples) == test_case.expected_sample_count


@pytest.mark.parametrize(
    "test_case",
    [
        SqlTestExecutionTestCase(
            description="error on invalid SQL stops chain early",
            chain_steps=(
                (
                    "bad_model",
                    "SELECT * FROM nonexistent_table_xyz",
                    "SELECT 1 AS id",
                ),
                (
                    "never_reached",
                    "SELECT 1 AS id",
                    "SELECT 1 AS id",
                ),
            ),
            expected_outcome=SqlTestOutcome.ERROR,
            expected_step_count=1,
            expected_error_fragment="nonexistent_table_xyz",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_sql_when_executing_test_then_errors(
    test_case: SqlTestExecutionTestCase,
    adapter: DuckDbAdapter,
    connection: Any,
) -> None:
    result: SqlTestExecutionResult = run_sql_test(
        test_case=test_case, adapter=adapter, connection=connection
    )

    assert result.outcome == test_case.expected_outcome
    verify_test_result(result=result, test_case=test_case)


@pytest.mark.parametrize(
    "test_case",
    [
        SqlTestExecutionTestCase(
            description="oversized combined unit test sql fails with clear guidance",
            chain_steps=(
                (
                    "wide_model",
                    "SELECT 1 AS col_1, 2 AS col_2, 3 AS col_3, 4 AS col_4, 5 AS col_5",
                    "SELECT 1 AS col_1, 2 AS col_2, 3 AS col_3, 4 AS col_4, 5 AS col_5",
                ),
            ),
            expected_outcome=SqlTestOutcome.ERROR,
            expected_step_count=1,
            expected_error_fragment="wide_model",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_oversized_unit_test_sql_when_executing_then_it_returns_clear_error(
    test_case: SqlTestExecutionTestCase,
    connection: Any,
) -> None:
    result: SqlTestExecutionResult = run_sql_test(
        test_case=test_case,
        adapter=TinySqlLimitDuckDbAdapter(),
        connection=connection,
    )

    assert result.outcome == test_case.expected_outcome
    assert result.error_message is not None
    assert result.error_code == "T001"
    assert result.step_results[0].error_code == "T001"
    assert "maximum of 80 bytes" in result.error_message
    assert "scenario test" in result.error_message
    verify_test_result(result=result, test_case=test_case)


@pytest.mark.parametrize(
    "test_case",
    [
        OutputStorageTestCase(
            description="an output query the warehouse cannot compute errors the test",
            chain_steps=(("orders", "SELECT 1 AS order_id", "SELECT 1 AS order_id"),),
            storage_error="Numeric value 'cluster::r1' is not recognized",
            output_fails=True,
            expected_outcome=SqlTestOutcome.ERROR,
            expected_error_fragment="Numeric value 'cluster::r1' is not recognized",
        ),
        OutputStorageTestCase(
            description="a session that cannot store outputs still compares inline",
            chain_steps=(("orders", "SELECT 1 AS order_id", "SELECT 1 AS order_id"),),
            storage_error="temporary tables are not allowed in this session",
            output_fails=False,
            expected_outcome=SqlTestOutcome.PASS,
            expected_error_fragment="",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_output_that_cannot_be_stored_when_executing_then_only_query_errors_fail(
    test_case: OutputStorageTestCase, connection: Any
) -> None:
    result: SqlTestExecutionResult = execute_sql_test(
        test_entry=build_sql_test_plan_entry(name="orders_ids", chain_steps=test_case.chain_steps),
        adapter=StorageFailingDuckDbAdapter(
            error=test_case.storage_error, output_fails=test_case.output_fails
        ),
        connection=connection,
    )

    assert result.outcome == test_case.expected_outcome, result.error_message
    assert test_case.expected_error_fragment in (result.error_message or "")


@pytest.mark.parametrize(
    "test_case",
    [
        LaterStepStorageTestCase(
            description="a computable second output that cannot be stored compares inline",
            chain_steps=(
                ("stg_orders", "SELECT 1 AS order_id", "SELECT 1 AS order_id"),
                (
                    "orders",
                    "WITH __ref__stg_orders AS (SELECT 1 AS order_id)\n"
                    "SELECT order_id + 1 AS order_id FROM __ref__stg_orders",
                    "SELECT 2 AS order_id",
                ),
            ),
            expected_outcome=SqlTestOutcome.PASS,
            expected_error_fragment="",
            unexpected_error_fragment="does not exist",
        ),
        LaterStepStorageTestCase(
            description="a second output that fails on its own reports the warehouse error",
            chain_steps=(
                ("stg_orders", "SELECT 1 AS order_id", "SELECT 1 AS order_id"),
                (
                    "orders",
                    "WITH __ref__stg_orders AS (SELECT 1 AS order_id)\n"
                    "SELECT order_id + CAST('cluster::r1' AS INTEGER) AS order_id "
                    "FROM __ref__stg_orders",
                    "SELECT 2 AS order_id",
                ),
            ),
            expected_outcome=SqlTestOutcome.ERROR,
            expected_error_fragment="Could not convert string",
            unexpected_error_fragment="does not exist",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_later_step_that_cannot_be_stored_when_executing_then_it_is_checked_inline(
    test_case: LaterStepStorageTestCase, connection: Any
) -> None:
    result: SqlTestExecutionResult = execute_sql_test(
        test_entry=build_sql_test_plan_entry(name="orders_ids", chain_steps=test_case.chain_steps),
        adapter=SecondStorageFailingDuckDbAdapter(),
        connection=connection,
    )

    assert result.outcome == test_case.expected_outcome, result.error_message
    assert test_case.expected_error_fragment in (result.error_message or "")
    assert test_case.unexpected_error_fragment not in (result.error_message or "")


@pytest.mark.parametrize(
    "test_case",
    [
        EngineInternalErrorTestCase(
            description="an engine assertion error storing the output compares inline",
            chain_steps=(("orders", "SELECT 1 AS order_id", "SELECT 1 AS order_id"),),
            raise_internal_error=True,
            expected_outcome=SqlTestOutcome.PASS,
        ),
        EngineInternalErrorTestCase(
            description="an engine assertion error does not hide a mismatch",
            chain_steps=(("orders", "SELECT 1 AS order_id", "SELECT 2 AS order_id"),),
            raise_internal_error=True,
            expected_outcome=SqlTestOutcome.FAIL,
        ),
        EngineInternalErrorTestCase(
            description="two equal windows over a grouped constant fixture pass",
            chain_steps=(
                (
                    "orders",
                    "SELECT MAX(amount) OVER (PARTITION BY order_id) AS high, "
                    "MAX(amount) OVER (PARTITION BY order_id) AS top "
                    "FROM (SELECT 1 AS order_id, 1 AS amount) GROUP BY order_id, amount",
                    "SELECT 1 AS high, 1 AS top",
                ),
            ),
            raise_internal_error=False,
            expected_outcome=SqlTestOutcome.PASS,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_engine_internal_error_storing_output_when_executing_then_compares_inline(
    test_case: EngineInternalErrorTestCase, connection: Any
) -> None:
    result: SqlTestExecutionResult = execute_sql_test(
        test_entry=build_sql_test_plan_entry(name="orders_ids", chain_steps=test_case.chain_steps),
        adapter=InternalErrorOnStoreDuckDbAdapter(fail=test_case.raise_internal_error),
        connection=connection,
    )

    assert result.outcome == test_case.expected_outcome, result.error_message
