use sqlbuild_sqltext::sql_scan::main::dialect_lexical_syntax::dialect_lexical_syntax;

use crate::compiler::_helpers::sql_tests::expected_columns::{UnreadableColumns, expected_columns};
use crate::compiler::_helpers::sql_tests::rendering::sql_test_parser;
use crate::compiler::tests::test_types::ExpectedColumnsTestCase;

#[test]
fn given_expected_cte_bodies_when_reading_columns_then_authored_names_or_none_are_returned() {
    let test_cases = [
        ExpectedColumnsTestCase {
            description: "aliases and bare or qualified columns",
            dialect: "duckdb",
            sql: "SELECT 1 AS order_id, o.customer_id, amount FROM orders AS o",
            expected_result: Ok(&["order_id", "customer_id", "amount"]),
        },
        ExpectedColumnsTestCase {
            description: "quoted identifiers keep authored spelling",
            dialect: "snowflake",
            sql: "SELECT 1 AS \"Order Id\", 'paid' AS Status",
            expected_result: Ok(&["\"Order Id\"", "Status"]),
        },
        ExpectedColumnsTestCase {
            description: "bracketed identifiers keep authored spelling",
            dialect: "tsql",
            sql: "SELECT 1 AS [Order Id], 2 AS amount",
            expected_result: Ok(&["[Order Id]", "amount"]),
        },
        ExpectedColumnsTestCase {
            description: "set operations use the first branch",
            dialect: "duckdb",
            sql: "SELECT 1 AS order_id, 10 AS amount UNION ALL SELECT 2, 20",
            expected_result: Ok(&["order_id", "amount"]),
        },
        ExpectedColumnsTestCase {
            description: "star over aliased values uses the alias list",
            dialect: "duckdb",
            sql: "SELECT * FROM (VALUES (1, 'paid'), (2, 'open')) AS t(order_id, status)",
            expected_result: Ok(&["order_id", "status"]),
        },
        ExpectedColumnsTestCase {
            description: "leading WITH uses the final projection",
            dialect: "duckdb",
            sql: "WITH picked AS (SELECT 1 AS a, 2 AS b) SELECT b FROM picked",
            expected_result: Ok(&["b"]),
        },
        ExpectedColumnsTestCase {
            description: "non-ASCII text before an identifier keeps its spelling",
            dialect: "duckdb",
            sql: "SELECT '订单' AS label, 1 AS \"数量\"",
            expected_result: Ok(&["label", "\"数量\""]),
        },
        ExpectedColumnsTestCase {
            description: "a Snowflake reference in a join reads as a relation",
            dialect: "snowflake",
            sql: "SELECT p.row_key, e.measure_a FROM expected AS e \
                  INNER JOIN __ref(\"model_a\") AS p ON p.source_key = e.source_key",
            expected_result: Ok(&["row_key", "measure_a"]),
        },
        ExpectedColumnsTestCase {
            description: "a Snowflake reference in a WHERE subquery reads as a relation",
            dialect: "snowflake",
            sql: "SELECT e.source_key AS row_key FROM expected AS e \
                  WHERE e.source_key IN (SELECT source_key FROM __ref(\"model_a\"))",
            expected_result: Ok(&["row_key"]),
        },
        ExpectedColumnsTestCase {
            description: "a Snowflake table function marker reads inside TABLE()",
            dialect: "snowflake",
            sql: "SELECT t.order_id FROM __table_fn(\"orders_for\")(1) AS t",
            expected_result: Ok(&["order_id"]),
        },
        ExpectedColumnsTestCase {
            description: "a column after a multi-byte reference keeps its spelling",
            dialect: "snowflake",
            sql: "SELECT p.\"Größe\" FROM __ref(\"größen\") AS p",
            expected_result: Ok(&["\"Größe\""]),
        },
        ExpectedColumnsTestCase {
            description: "a bare Snowflake table function stops the parse where it stands",
            dialect: "snowflake",
            sql: "SELECT p.row_key\nFROM orders_for('x') AS p",
            expected_result: Err(UnreadableColumns::Unparsed {
                reason: "Expected TABLE( ) around a table function".to_owned(),
                line: 2,
                column: 17,
            }),
        },
        ExpectedColumnsTestCase {
            description: "multibyte text before a Snowflake parse error keeps its column",
            dialect: "snowflake",
            sql: "SELECT 'größé' AS label FROM orders WHERE row_key = = 1",
            expected_result: Err(UnreadableColumns::Unparsed {
                reason: "Unexpected token: Eq".to_owned(),
                line: 1,
                column: 53,
            }),
        },
        ExpectedColumnsTestCase {
            description: "an error inside a Snowflake table function's arguments is placed as written",
            dialect: "snowflake",
            sql: "SELECT * FROM (SELECT * FROM __table_fn(\"f\")(1, )) AS t",
            expected_result: Err(UnreadableColumns::Unparsed {
                reason: "Unexpected token: RParen".to_owned(),
                line: 1,
                column: 49,
            }),
        },
        ExpectedColumnsTestCase {
            description: "a PostgreSQL SELECT with no projection names no columns",
            dialect: "postgres",
            sql: "SELECT FROM __ref(\"orders\")",
            expected_result: Err(UnreadableColumns::Unnamed("it names no columns".to_owned())),
        },
        ExpectedColumnsTestCase {
            description: "star from another relation is not explicit",
            dialect: "duckdb",
            sql: "SELECT * FROM orders",
            expected_result: Err(UnreadableColumns::Unnamed(
                "its SELECT * names no columns".to_owned(),
            )),
        },
        ExpectedColumnsTestCase {
            description: "star with exclusions is not explicit",
            dialect: "duckdb",
            sql: "SELECT * EXCLUDE (amount) FROM (VALUES (1, 2)) AS t(order_id, amount)",
            expected_result: Err(UnreadableColumns::Unnamed(
                "its SELECT * names no columns".to_owned(),
            )),
        },
        ExpectedColumnsTestCase {
            description: "unaliased expressions are not explicit",
            dialect: "duckdb",
            sql: "SELECT 1 AS order_id, amount + 1 FROM orders",
            expected_result: Err(UnreadableColumns::Unnamed(
                "its output column 2 is neither a bare column nor an alias".to_owned(),
            )),
        },
        ExpectedColumnsTestCase {
            description: "duplicate names keep full-row comparison",
            dialect: "duckdb",
            sql: "SELECT 1 AS order_id, 2 AS ORDER_ID",
            expected_result: Err(UnreadableColumns::Unnamed(
                "it names column ORDER_ID twice".to_owned(),
            )),
        },
        ExpectedColumnsTestCase {
            description: "unparsable SQL is not explicit",
            dialect: "duckdb",
            sql: "SELECT FROM WHERE",
            expected_result: Err(UnreadableColumns::Unparsed {
                reason: "Syntax error at or near 'WHERE'".to_owned(),
                line: 1,
                column: 13,
            }),
        },
    ];

    for test_case in test_cases
        .into_iter()
        .filter(|test_case| sql_test_parser(Some(test_case.dialect)).is_some())
    {
        let parser = sql_test_parser(Some(test_case.dialect)).expect("native parser");
        assert_eq!(
            expected_columns(
                test_case.sql,
                parser,
                &dialect_lexical_syntax(test_case.dialect),
            ),
            test_case
                .expected_result
                .map(|columns| columns.iter().map(ToString::to_string).collect()),
            "{}",
            test_case.description
        );
    }
}
