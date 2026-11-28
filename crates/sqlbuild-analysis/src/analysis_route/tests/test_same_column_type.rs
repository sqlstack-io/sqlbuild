use crate::analysis_route::main::same_column_type::same_column_type;
use crate::analysis_route::tests::test_types::{DialectTypeMatchTestCase, EngineTypeMatchTestCase};

#[test]
fn given_declared_and_snowflake_listed_types_when_comparing_then_default_spellings_match() {
    let test_cases = [
        EngineTypeMatchTestCase {
            description: "an unsized VARCHAR is VARCHAR(16777216)",
            declared: "VARCHAR",
            inferred: "VARCHAR(16777216)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "TEXT and STRING are VARCHAR(16777216)",
            declared: "TEXT",
            inferred: "VARCHAR(16777216)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "STRING is VARCHAR(16777216)",
            declared: "STRING",
            inferred: "VARCHAR(16777216)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "a bare NUMBER is NUMBER(38,0)",
            declared: "NUMBER",
            inferred: "NUMBER(38,0)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "a bare DECIMAL is NUMBER(38,0)",
            declared: "DECIMAL",
            inferred: "NUMBER(38,0)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "INT is NUMBER(38,0)",
            declared: "INT",
            inferred: "NUMBER(38,0)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "BIGINT is NUMBER(38,0)",
            declared: "BIGINT",
            inferred: "NUMBER(38,0)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "NUMBER(18) is NUMBER(18,0)",
            declared: "NUMBER(18)",
            inferred: "NUMBER(18,0)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "DOUBLE is FLOAT",
            declared: "DOUBLE",
            inferred: "FLOAT",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "a stated timestamp precision meets the listed unstated one",
            declared: "TIMESTAMP_NTZ(9)",
            inferred: "TIMESTAMP_NTZ",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "TIMESTAMP_TZ is the TIMESTAMP_TZ(9) SQLLoad creates",
            declared: "TIMESTAMP_TZ",
            inferred: "TIMESTAMP_TZ(9)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "TIMESTAMP_TZ(9) is a listed TIMESTAMP_TZ",
            declared: "TIMESTAMP_TZ(9)",
            inferred: "TIMESTAMP_TZ",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "a stated lower timestamp precision is another type",
            declared: "TIMESTAMP_NTZ(3)",
            inferred: "TIMESTAMP_NTZ",
            expected_same_type: false,
        },
        EngineTypeMatchTestCase {
            description: "spelling case does not matter",
            declared: "varchar",
            inferred: "VARCHAR(16777216)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "a shorter VARCHAR is a different type",
            declared: "VARCHAR(10)",
            inferred: "VARCHAR(16777216)",
            expected_same_type: false,
        },
        EngineTypeMatchTestCase {
            description: "a scaled NUMBER is not an integer",
            declared: "NUMBER(18,2)",
            inferred: "NUMBER(38,0)",
            expected_same_type: false,
        },
        EngineTypeMatchTestCase {
            description: "a string is not a number",
            declared: "VARCHAR",
            inferred: "NUMBER(38,0)",
            expected_same_type: false,
        },
        EngineTypeMatchTestCase {
            description: "TIMESTAMP_TZ is not TIMESTAMP_NTZ",
            declared: "TIMESTAMP_TZ",
            inferred: "TIMESTAMP_NTZ",
            expected_same_type: false,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            same_column_type(Some("snowflake"), test_case.declared, test_case.inferred),
            test_case.expected_same_type,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_dialect_without_a_native_module_when_comparing_then_only_equal_text_matches() {
    let test_cases = [
        EngineTypeMatchTestCase {
            description: "equal text matches",
            declared: "VARCHAR",
            inferred: "varchar",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "a default length is not assumed",
            declared: "VARCHAR",
            inferred: "VARCHAR(16777216)",
            expected_same_type: false,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            same_column_type(None, test_case.declared, test_case.inferred),
            test_case.expected_same_type,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_declared_and_clickhouse_listed_types_when_comparing_then_aliases_match_what_clickhouse_creates()
 {
    let test_cases = [
        EngineTypeMatchTestCase {
            description: "BIGINT is the Nullable(Int64) ClickHouse creates for it",
            declared: "BIGINT",
            inferred: "Nullable(Int64)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "TEXT is Nullable(String)",
            declared: "TEXT",
            inferred: "Nullable(String)",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "DateTime64(6) is Nullable(DateTime64(6))",
            declared: "DateTime64(6)",
            inferred: "Nullable(DateTime64(6))",
            expected_same_type: true,
        },
        EngineTypeMatchTestCase {
            description: "TIMESTAMP is ClickHouse's DateTime, which holds whole seconds",
            declared: "TIMESTAMP",
            inferred: "Nullable(DateTime64(6))",
            expected_same_type: false,
        },
        EngineTypeMatchTestCase {
            description: "INTEGER is Int32, not Int64",
            declared: "INTEGER",
            inferred: "Nullable(Int64)",
            expected_same_type: false,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            same_column_type(Some("clickhouse"), test_case.declared, test_case.inferred),
            test_case.expected_same_type,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_default_precision_spelt_both_ways_when_comparing_per_dialect_then_only_real_differences_differ()
 {
    let test_cases = [
        DialectTypeMatchTestCase {
            description: "a bare DuckDB DECIMAL is DECIMAL(18,3)",
            dialect: "duckdb",
            declared: "DECIMAL",
            listed: "DECIMAL(18,3)",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "DuckDB DECIMAL(18,3) is a bare DECIMAL",
            dialect: "duckdb",
            declared: "DECIMAL(18,3)",
            listed: "DECIMAL",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "DuckDB DECIMAL(18,2) is not a bare DECIMAL",
            dialect: "duckdb",
            declared: "DECIMAL(18,2)",
            listed: "DECIMAL",
            expected_same_type: false,
        },
        DialectTypeMatchTestCase {
            description: "a Postgres TIMESTAMP is TIMESTAMP(6)",
            dialect: "postgres",
            declared: "TIMESTAMP",
            listed: "TIMESTAMP(6)",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "Postgres TIMESTAMPTZ(6) is TIMESTAMPTZ",
            dialect: "postgres",
            declared: "TIMESTAMPTZ(6)",
            listed: "TIMESTAMPTZ",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "Postgres TIMESTAMP(3) is not TIMESTAMP",
            dialect: "postgres",
            declared: "TIMESTAMP(3)",
            listed: "TIMESTAMP",
            expected_same_type: false,
        },
        DialectTypeMatchTestCase {
            description: "a bare Databricks DECIMAL is DECIMAL(10,0)",
            dialect: "databricks",
            declared: "DECIMAL",
            listed: "DECIMAL(10,0)",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "Databricks DECIMAL(10,0) is a bare DECIMAL",
            dialect: "databricks",
            declared: "DECIMAL(10,0)",
            listed: "DECIMAL",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "Databricks DECIMAL(10,2) is not a bare DECIMAL",
            dialect: "databricks",
            declared: "DECIMAL(10,2)",
            listed: "DECIMAL",
            expected_same_type: false,
        },
        DialectTypeMatchTestCase {
            description: "a bare BigQuery NUMERIC is NUMERIC(38,9)",
            dialect: "bigquery",
            declared: "NUMERIC",
            listed: "NUMERIC(38,9)",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "BigQuery NUMERIC(38,9) is a bare NUMERIC",
            dialect: "bigquery",
            declared: "NUMERIC(38,9)",
            listed: "NUMERIC",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "BigQuery NUMERIC(10,2) is not a bare NUMERIC",
            dialect: "bigquery",
            declared: "NUMERIC(10,2)",
            listed: "NUMERIC",
            expected_same_type: false,
        },
        DialectTypeMatchTestCase {
            description: "a bare BigQuery NUMERIC is not BIGNUMERIC(38,9)",
            dialect: "bigquery",
            declared: "NUMERIC",
            listed: "BIGNUMERIC(38,9)",
            expected_same_type: false,
        },
        DialectTypeMatchTestCase {
            description: "BigQuery NUMERIC(10,2) is not BIGNUMERIC(10,2)",
            dialect: "bigquery",
            declared: "NUMERIC(10,2)",
            listed: "BIGNUMERIC(10,2)",
            expected_same_type: false,
        },
        DialectTypeMatchTestCase {
            description: "a bare BigQuery BIGNUMERIC is BIGNUMERIC(76,38)",
            dialect: "bigquery",
            declared: "BIGNUMERIC",
            listed: "BIGNUMERIC(76,38)",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "a SQL Server DATETIME2 is DATETIME2(7)",
            dialect: "sqlserver",
            declared: "DATETIME2",
            listed: "DATETIME2(7)",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "SQL Server DECIMAL(18,0) is a bare DECIMAL",
            dialect: "sqlserver",
            declared: "DECIMAL(18,0)",
            listed: "DECIMAL",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "SQL Server DATETIME2(3) is not DATETIME2",
            dialect: "sqlserver",
            declared: "DATETIME2(3)",
            listed: "DATETIME2",
            expected_same_type: false,
        },
        DialectTypeMatchTestCase {
            description: "Snowflake NUMBER(38,0) is a bare NUMBER",
            dialect: "snowflake",
            declared: "NUMBER(38,0)",
            listed: "NUMBER",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "Snowflake TIMESTAMP_LTZ(9) is TIMESTAMP_LTZ",
            dialect: "snowflake",
            declared: "TIMESTAMP_LTZ(9)",
            listed: "TIMESTAMP_LTZ",
            expected_same_type: true,
        },
        DialectTypeMatchTestCase {
            description: "Snowflake TIMESTAMP_LTZ(6) is not TIMESTAMP_LTZ",
            dialect: "snowflake",
            declared: "TIMESTAMP_LTZ(6)",
            listed: "TIMESTAMP_LTZ",
            expected_same_type: false,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            same_column_type(
                Some(test_case.dialect),
                test_case.declared,
                test_case.listed
            ),
            test_case.expected_same_type,
            "{}",
            test_case.description
        );
    }
}
