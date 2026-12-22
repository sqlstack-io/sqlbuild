use crate::sql_tokens::main::query_fingerprint::query_fingerprint;
use crate::sql_tokens::tests::test_types::DialectFingerprintTestCase;

#[test]
fn given_each_warehouse_dialect_when_fingerprinting_then_its_tokens_are_built_in() {
    let test_cases = [
        DialectFingerprintTestCase {
            description: "BigQuery SQL fingerprints with BigQuery's own tokens",
            dialect: "bigquery",
            expected_built_in: true,
        },
        DialectFingerprintTestCase {
            description: "ClickHouse SQL fingerprints with ClickHouse's own tokens",
            dialect: "clickhouse",
            expected_built_in: true,
        },
        DialectFingerprintTestCase {
            description: "Databricks SQL fingerprints with Databricks's own tokens",
            dialect: "databricks",
            expected_built_in: true,
        },
        DialectFingerprintTestCase {
            description: "DuckDB SQL fingerprints with DuckDB's own tokens",
            dialect: "duckdb",
            expected_built_in: true,
        },
        DialectFingerprintTestCase {
            description: "PostgreSQL SQL fingerprints with PostgreSQL's own tokens",
            dialect: "postgres",
            expected_built_in: true,
        },
        DialectFingerprintTestCase {
            description: "Snowflake SQL fingerprints with Snowflake's own tokens",
            dialect: "snowflake",
            expected_built_in: true,
        },
        DialectFingerprintTestCase {
            description: "SQLite SQL fingerprints with SQLite's own tokens",
            dialect: "sqlite",
            expected_built_in: true,
        },
        DialectFingerprintTestCase {
            description: "SQL Server SQL fingerprints with SQL Server's own tokens",
            dialect: "tsql",
            expected_built_in: true,
        },
    ];
    for test_case in test_cases {
        assert_eq!(
            query_fingerprint("select id, amount from orders", test_case.dialect).is_ok(),
            test_case.expected_built_in,
            "{}",
            test_case.description
        );
    }
}
