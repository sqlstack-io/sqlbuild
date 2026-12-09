from __future__ import annotations

import pytest

from sqlbuild._native import ModelPlanEntry, SchemaDynamicColumnFamily
from sqlbuild.adapter.contract.classes.base_adapter import BaseAdapter
from sqlbuild.adapter.contract.models import ColumnInfo
from sqlbuild.errors.contracts.exceptions import ExecutorInputError
from sqlbuild.executor.run._helpers.validation.contracts import (
    declared_order_sql,
    validate_runtime_contract,
)
from tests.unit.src.sqlbuild.executor.run._helpers._test_types import (
    DeclaredOrderProbeTestCase,
    RuntimeContractValidationTestCase,
)
from tests.unit.src.sqlbuild.executor.run._helpers.helpers import (
    RecordingConnection,
    build_contract_model_plan_entry,
    build_recording_adapter,
)


@pytest.mark.parametrize(
    "test_case",
    [
        RuntimeContractValidationTestCase(
            description="skips non-enforced contract",
            contract_enforced=False,
            contract_columns=(ColumnInfo(name="id", type="INTEGER"),),
            actual_columns=(
                ColumnInfo(name="id", type="INTEGER"),
                ColumnInfo(name="extra_column", type="VARCHAR"),
            ),
            expected_valid=True,
        ),
        RuntimeContractValidationTestCase(
            description="allows runtime columns covered by one typed dynamic family",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="customer_id", type="INTEGER"),),
            contract_dynamic_columns=(
                SchemaDynamicColumnFamily(
                    name="category_amounts",
                    pivot_column="category",
                    value_column="amount",
                    aggregate="MAX",
                    type="DECIMAL(12,2)",
                ),
            ),
            actual_columns=(
                ColumnInfo(name="customer_id", type="INTEGER"),
                ColumnInfo(name="books", type="DECIMAL(12,2)"),
                ColumnInfo(name="games", type="DECIMAL(12,2)"),
            ),
            expected_valid=True,
        ),
        RuntimeContractValidationTestCase(
            description="allows exact enforced contract with compatible types",
            contract_enforced=True,
            contract_columns=(
                ColumnInfo(name="id", type="INTEGER"),
                ColumnInfo(name="status", type="VARCHAR"),
            ),
            actual_columns=(
                ColumnInfo(name="id", type="INT"),
                ColumnInfo(name="status", type="VARCHAR"),
            ),
            expected_valid=True,
        ),
        RuntimeContractValidationTestCase(
            description="allows a DuckDB DECIMAL listed with its default precision",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="amount", type="DECIMAL"),),
            actual_columns=(ColumnInfo(name="amount", type="DECIMAL(18,3)"),),
            dialect="duckdb",
            expected_valid=True,
        ),
        RuntimeContractValidationTestCase(
            description="allows a DuckDB DATETIME listed as TIMESTAMP",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="ordered_at", type="DATETIME"),),
            actual_columns=(ColumnInfo(name="ordered_at", type="TIMESTAMP"),),
            dialect="duckdb",
            expected_valid=True,
        ),
        RuntimeContractValidationTestCase(
            description="allows a DuckDB INT8 listed as BIGINT",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="order_id", type="INT8"),),
            actual_columns=(ColumnInfo(name="order_id", type="BIGINT"),),
            dialect="duckdb",
            expected_valid=True,
        ),
        # Snowflake documents DOUBLE, DOUBLE PRECISION and REAL as "Synonymous with FLOAT":
        # https://docs.snowflake.com/en/sql-reference/data-types-numeric#label-data-type-double-precision
        RuntimeContractValidationTestCase(
            description="allows a Snowflake DOUBLE listed as FLOAT",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="weight", type="DOUBLE"),),
            actual_columns=(ColumnInfo(name="weight", type="FLOAT"),),
            dialect="snowflake",
            expected_valid=True,
        ),
        RuntimeContractValidationTestCase(
            description="allows a PostgreSQL TIMESTAMP(3) listed without its precision",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="ordered_at", type="TIMESTAMP(3)"),),
            actual_columns=(ColumnInfo(name="ordered_at", type="TIMESTAMP WITHOUT TIME ZONE"),),
            dialect="postgres",
            expected_valid=True,
        ),
        RuntimeContractValidationTestCase(
            description="allows a dynamic family DECIMAL listed with its default precision",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="customer_id", type="INTEGER"),),
            contract_dynamic_columns=(
                SchemaDynamicColumnFamily(
                    name="category_amounts",
                    pivot_column="category",
                    value_column="amount",
                    aggregate="MAX",
                    type="DECIMAL",
                ),
            ),
            actual_columns=(
                ColumnInfo(name="customer_id", type="INTEGER"),
                ColumnInfo(name="books", type="DECIMAL(18,3)"),
            ),
            dialect="duckdb",
            expected_valid=True,
        ),
        RuntimeContractValidationTestCase(
            description="allows untyped declared contract column",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="id", type=""),),
            actual_columns=(ColumnInfo(name="id", type="INTEGER"),),
            expected_valid=True,
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_valid_runtime_contract_when_validating_then_passes(
    test_case: RuntimeContractValidationTestCase,
) -> None:
    entry: ModelPlanEntry = build_contract_model_plan_entry(
        contract_enforced=test_case.contract_enforced,
        contract_columns=test_case.contract_columns,
        contract_dynamic_columns=test_case.contract_dynamic_columns,
    )

    validate_runtime_contract(
        entry=entry, actual_columns=test_case.actual_columns, dialect=test_case.dialect
    )

    assert test_case.expected_valid is True


@pytest.mark.parametrize(
    "test_case",
    [
        RuntimeContractValidationTestCase(
            description="rejects enforced contract with no declared columns",
            contract_enforced=True,
            contract_columns=(),
            actual_columns=(ColumnInfo(name="id", type="INTEGER"),),
            expected_valid=False,
            expected_error_fragment="declares no columns",
            expected_error_code="K007",
        ),
        RuntimeContractValidationTestCase(
            description="rejects missing runtime column",
            contract_enforced=True,
            contract_columns=(
                ColumnInfo(name="id", type="INTEGER"),
                ColumnInfo(name="status", type="VARCHAR"),
            ),
            actual_columns=(ColumnInfo(name="id", type="INTEGER"),),
            expected_valid=False,
            expected_error_fragment="missing columns: status",
            expected_error_code="K008",
        ),
        RuntimeContractValidationTestCase(
            description="rejects extra runtime column",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="id", type="INTEGER"),),
            actual_columns=(
                ColumnInfo(name="id", type="INTEGER"),
                ColumnInfo(name="extra_column", type="VARCHAR"),
            ),
            expected_valid=False,
            expected_error_fragment="extra columns: extra_column",
            expected_error_code="K009",
        ),
        RuntimeContractValidationTestCase(
            description="rejects incompatible runtime type",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="id", type="INTEGER"),),
            actual_columns=(ColumnInfo(name="id", type="VARCHAR"),),
            expected_valid=False,
            expected_error_fragment="has type VARCHAR but contract declares INTEGER",
            expected_error_code="K010",
        ),
        RuntimeContractValidationTestCase(
            description="rejects a DuckDB DECIMAL listed with a different precision",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="amount", type="DECIMAL"),),
            actual_columns=(ColumnInfo(name="amount", type="DECIMAL(12,2)"),),
            dialect="duckdb",
            expected_valid=False,
            expected_error_fragment=r"has type DECIMAL\(12,2\) but contract declares DECIMAL",
            expected_error_code="K010",
        ),
        RuntimeContractValidationTestCase(
            description="rejects a DuckDB INT8 listed as INTEGER",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="order_id", type="INT8"),),
            actual_columns=(ColumnInfo(name="order_id", type="INTEGER"),),
            dialect="duckdb",
            expected_valid=False,
            expected_error_fragment="has type INTEGER but contract declares INT8",
            expected_error_code="K010",
        ),
        RuntimeContractValidationTestCase(
            description="rejects runtime dynamic column with incompatible family type",
            contract_enforced=True,
            contract_columns=(ColumnInfo(name="customer_id", type="INTEGER"),),
            contract_dynamic_columns=(
                SchemaDynamicColumnFamily(
                    name="category_amounts",
                    pivot_column="category",
                    value_column="amount",
                    aggregate="MAX",
                    type="DECIMAL(12,2)",
                ),
            ),
            actual_columns=(
                ColumnInfo(name="customer_id", type="INTEGER"),
                ColumnInfo(name="books", type="VARCHAR"),
            ),
            expected_valid=False,
            expected_error_fragment="dynamic column 'books' has type VARCHAR",
            expected_error_code="K010",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_invalid_runtime_contract_when_validating_then_raises(
    test_case: RuntimeContractValidationTestCase,
) -> None:
    entry: ModelPlanEntry = build_contract_model_plan_entry(
        contract_enforced=test_case.contract_enforced,
        contract_columns=test_case.contract_columns,
        contract_dynamic_columns=test_case.contract_dynamic_columns,
    )
    assert test_case.expected_error_fragment is not None

    with pytest.raises(ExecutorInputError, match=test_case.expected_error_fragment) as exc_info:
        validate_runtime_contract(
            entry=entry, actual_columns=test_case.actual_columns, dialect=test_case.dialect
        )

    assert test_case.expected_valid is False
    assert exc_info.value.code == test_case.expected_error_code


@pytest.mark.parametrize(
    "test_case",
    [
        DeclaredOrderProbeTestCase(
            description="Snowflake still renames a selected name that keeps its authored case",
            adapter_name="snowflake",
            declared_names=('"order_id"', "amount"),
            inferred_names=("order_id", "amount"),
            produced_names=("ORDER_ID", "AMOUNT"),
            expected_probes=1,
            expected_sql_start='SELECT "ORDER_ID" AS "order_id", "AMOUNT" FROM (',
        ),
        DeclaredOrderProbeTestCase(
            description="PostgreSQL runs no probe when a quoted declared name already matches",
            adapter_name="postgres",
            declared_names=('"listingId"',),
            inferred_names=("listingId",),
            produced_names=("listingId",),
            expected_probes=0,
            expected_sql_start="SELECT 1",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_declared_spelling_when_ordering_then_probes_only_when_a_rename_may_be_needed(
    test_case: DeclaredOrderProbeTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    adapter: BaseAdapter = build_recording_adapter(test_case.adapter_name)
    probes: list[str] = []

    def query_column_names(*, connection: object, sql: str) -> tuple[str, ...]:
        probes.append(sql)
        return test_case.produced_names

    monkeypatch.setattr(adapter, "query_column_names", query_column_names)
    entry: ModelPlanEntry = build_contract_model_plan_entry(
        contract_enforced=True,
        contract_columns=tuple(
            ColumnInfo(name=name, type="BIGINT") for name in test_case.declared_names
        ),
        expected_output_columns=test_case.inferred_names,
    )

    sql: str = declared_order_sql(
        adapter=adapter, connection=RecordingConnection(), entry=entry, sql="SELECT 1"
    )

    assert (len(probes), sql.startswith(test_case.expected_sql_start)) == (
        test_case.expected_probes,
        True,
    ), sql
