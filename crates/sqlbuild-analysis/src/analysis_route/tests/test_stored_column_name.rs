use crate::analysis_route::main::stored_column_name::stored_column_name;
use crate::analysis_route::tests::test_types::StoredColumnNameTestCase;

#[test]
fn given_a_declared_column_name_when_storing_then_each_dialect_keeps_or_folds_it_as_its_warehouse_does()
 {
    let test_cases = [
        StoredColumnNameTestCase {
            description: "BigQuery keeps the spelling it compares without case",
            dialect: Some("bigquery"),
            name: "Order_ID",
            quoted: false,
            expected_stored: "Order_ID",
        },
        StoredColumnNameTestCase {
            description: "DuckDB keeps the spelling it compares without case",
            dialect: Some("duckdb"),
            name: "Order_ID",
            quoted: false,
            expected_stored: "Order_ID",
        },
        StoredColumnNameTestCase {
            description: "PostgreSQL folds an unquoted name to lower case",
            dialect: Some("postgres"),
            name: "Order_ID",
            quoted: false,
            expected_stored: "order_id",
        },
        StoredColumnNameTestCase {
            description: "PostgreSQL keeps a quoted name",
            dialect: Some("postgres"),
            name: "Order_ID",
            quoted: true,
            expected_stored: "Order_ID",
        },
        StoredColumnNameTestCase {
            description: "Snowflake folds an unquoted name to upper case",
            dialect: Some("snowflake"),
            name: "Order_ID",
            quoted: false,
            expected_stored: "ORDER_ID",
        },
        StoredColumnNameTestCase {
            description: "ClickHouse keeps the spelling it compares exactly",
            dialect: Some("clickhouse"),
            name: "Order_ID",
            quoted: false,
            expected_stored: "Order_ID",
        },
        StoredColumnNameTestCase {
            description: "without a dialect the name stays as written",
            dialect: None,
            name: "Order_ID",
            quoted: false,
            expected_stored: "Order_ID",
        },
    ];

    for test_case in test_cases {
        assert_eq!(
            stored_column_name(test_case.dialect, test_case.name, test_case.quoted),
            test_case.expected_stored,
            "{}",
            test_case.description
        );
    }
}
