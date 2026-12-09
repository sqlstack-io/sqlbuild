use crate::analysis_route::main::key_names_column::key_names_column;
use crate::analysis_route::tests::test_types::KeyNamesColumnTestCase;

#[test]
fn given_a_key_spelled_unlike_its_contract_column_when_matching_then_it_names_the_column_only_as_the_warehouse_reads_it()
 {
    let test_cases = [
        KeyNamesColumnTestCase {
            description: "DuckDB reads a key in any case",
            dialect: Some("duckdb"),
            column: "Order_ID",
            key: "order_id",
            expected_match: true,
        },
        KeyNamesColumnTestCase {
            description: "BigQuery reads a key in any case",
            dialect: Some("bigquery"),
            column: "order_id",
            key: "Order_ID",
            expected_match: true,
        },
        KeyNamesColumnTestCase {
            description: "PostgreSQL folds the declared column to the key's lower case",
            dialect: Some("postgres"),
            column: "Order_ID",
            key: "order_id",
            expected_match: true,
        },
        KeyNamesColumnTestCase {
            description: "PostgreSQL quotes a mixed-case key, which then misses the folded column",
            dialect: Some("postgres"),
            column: "order_id",
            key: "Order_ID",
            expected_match: false,
        },
        KeyNamesColumnTestCase {
            description: "Snowflake upper-cases the key as it folds the column",
            dialect: Some("snowflake"),
            column: "Order_ID",
            key: "order_id",
            expected_match: true,
        },
        KeyNamesColumnTestCase {
            description: "ClickHouse compares exactly",
            dialect: Some("clickhouse"),
            column: "Order_ID",
            key: "order_id",
            expected_match: false,
        },
        KeyNamesColumnTestCase {
            description: "without a native module names compare exactly",
            dialect: Some("unknown_adapter"),
            column: "Order_ID",
            key: "order_id",
            expected_match: false,
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            key_names_column(test_case.dialect, test_case.column, test_case.key),
            test_case.expected_match,
            "{}",
            test_case.description
        );
    }
}
