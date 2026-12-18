use crate::tests::helpers::install_test_identity;
use serde_json::json;

use crate::engine::tests::helpers;
use crate::engine::tests::test_types::QueryFactsTestCase;

const IMPORT_RULES: &[&str] = &["SQBRMODEL101", "SQBRMODEL102"];
const ENUM_RULE: &[&str] = &["SQBRDECLARATION101"];
const NUMERIC_RULE: &[&str] = &["SQBRDECLARATION102"];
const NAMED_VALUE_RULES: &[&str] = &["SQBRDECLARATION103", "SQBRDECLARATION104"];
const ALL_DECLARATION_RULES: &[&str] = &[
    "SQBRDECLARATION101",
    "SQBRDECLARATION103",
    "SQBRDECLARATION104",
];
const OUTPUT_TYPE_RULE: &[&str] = &["SQBRCONTRACT105"];
const STATUS: &[&str] = &["status"];
const FLATTEN_RULE: &[&str] = &["SQBRPERFORMANCE101"];
macro_rules! orders_flattened {
    () => {
        "FROM __ref(\"raw_orders\") r, LATERAL FLATTEN(input => r.payload:orders) o, LATERAL FLATTEN(o.value:lines) l"
    };
}

#[test]
fn given_dialect_sql_when_reading_query_facts_then_findings_match_the_authored_sql()
-> Result<(), String> {
    install_test_identity();
    let test_cases = [
        QueryFactsTestCase {
            description: "a raw table joined to the first of several DuckDB FROM items is found",
            dialect: "duckdb",
            query_sql: "SELECT o.order_id\nFROM __ref(\"orders\") o JOIN analytics.customers c ON o.customer_id = c.customer_id,\n  __ref(\"products\") p",
            select: &["SQBRGRAPH102"],
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRGRAPH102", 2, 29, "raw qualified table")],
        },
        QueryFactsTestCase {
            description: "a raw table joined to a later DuckDB FROM item is found",
            dialect: "duckdb",
            query_sql: "SELECT o.order_id\nFROM __ref(\"orders\") o,\n  __ref(\"products\") p JOIN analytics.suppliers s ON p.supplier_id = s.supplier_id",
            select: &["SQBRGRAPH102"],
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRGRAPH102", 3, 28, "raw qualified table")],
        },
        QueryFactsTestCase {
            description: "a raw table joined to the first of several PostgreSQL FROM items is found",
            dialect: "postgres",
            query_sql: "SELECT o.order_id\nFROM __ref(\"orders\") o JOIN analytics.customers c ON o.customer_id = c.customer_id,\n  __ref(\"products\") p",
            select: &["SQBRGRAPH102"],
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRGRAPH102", 2, 29, "raw qualified table")],
        },
        QueryFactsTestCase {
            description: "a raw table joined to a later PostgreSQL FROM item is found",
            dialect: "postgres",
            query_sql: "SELECT o.order_id\nFROM __ref(\"orders\") o,\n  __ref(\"products\") p JOIN analytics.suppliers s ON p.supplier_id = s.supplier_id",
            select: &["SQBRGRAPH102"],
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRGRAPH102", 3, 28, "raw qualified table")],
        },
        QueryFactsTestCase {
            description: "a raw table joined to the first of several Snowflake FROM items is found",
            dialect: "snowflake",
            query_sql: "SELECT o.order_id\nFROM __ref(\"orders\") o JOIN analytics.customers c ON o.customer_id = c.customer_id,\n  __ref(\"products\") p",
            select: &["SQBRGRAPH102"],
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRGRAPH102", 2, 29, "raw qualified table")],
        },
        QueryFactsTestCase {
            description: "a raw table joined to a later Snowflake FROM item is found",
            dialect: "snowflake",
            query_sql: "SELECT o.order_id\nFROM __ref(\"orders\") o,\n  __ref(\"products\") p JOIN analytics.suppliers s ON p.supplier_id = s.supplier_id",
            select: &["SQBRGRAPH102"],
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRGRAPH102", 3, 28, "raw qualified table")],
        },
        QueryFactsTestCase {
            description: "a Snowflake // comment holds no dependency call",
            dialect: "snowflake",
            query_sql: "WITH imported AS (\n  SELECT * FROM __ref(\"orders\")\n  // replaced __ref(\"orders_v1\")\n)\nSELECT order_id FROM imported",
            select: IMPORT_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "an apostrophe in a Snowflake // comment opens no string",
            dialect: "snowflake",
            query_sql: "WITH imported AS (\n  // don't read the archive\n  SELECT * FROM __ref(\"orders\")\n)\nSELECT order_id FROM imported",
            select: IMPORT_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "an apostrophe in a BigQuery # comment opens no string, reported unavailable until SQLBuild parses the dialect",
            dialect: "bigquery",
            query_sql: "WITH imported AS (\n  # don't read the archive\n  SELECT * FROM __ref(\"orders\")\n)\nSELECT order_id FROM imported",
            select: IMPORT_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("L007", 1, 1, "cannot parse bigquery SQL for built-in rules")],
        },
        QueryFactsTestCase {
            description: "a DuckDB FROM-first import CTE star is exempt without a SELECT keyword",
            dialect: "duckdb",
            query_sql: "WITH imported AS (FROM __ref(\"orders\"))\nSELECT order_id FROM imported",
            select: IMPORT_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "a terminal DuckDB FROM-first star is anchored on its FROM keyword",
            dialect: "duckdb",
            query_sql: "WITH final AS (SELECT order_id FROM __ref(\"orders\"))\nFROM final",
            select: IMPORT_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRMODEL102", 2, 1, "SELECT * is allowed only")],
        },
        QueryFactsTestCase {
            description: "a FROM-first subquery does not take the outer star's position",
            dialect: "duckdb",
            query_sql: "WITH imported AS (SELECT * FROM __ref(\"orders\"))\nSELECT * FROM (FROM imported)",
            select: &["SQBRMODEL102"],
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRMODEL102", 2, 8, "SELECT * is allowed only")],
        },
        QueryFactsTestCase {
            description: "a SELECT subquery does not take the outer star's position",
            dialect: "duckdb",
            query_sql: "WITH imported AS (SELECT * FROM __ref(\"orders\"))\nSELECT * FROM (SELECT * FROM imported)",
            select: &["SQBRMODEL102"],
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRMODEL102", 2, 8, "SELECT * is allowed only")],
        },
        QueryFactsTestCase {
            description: "stars in plain set-operation branches are each reported",
            dialect: "duckdb",
            query_sql: "WITH imported AS (SELECT * FROM __ref(\"orders\"))\nSELECT * FROM (SELECT order_id FROM imported)\nUNION ALL\nSELECT * FROM (SELECT order_id FROM imported) AS s",
            select: &["SQBRMODEL102"],
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[
                ("SQBRMODEL102", 2, 8, "SELECT * is allowed only"),
                ("SQBRMODEL102", 4, 8, "SELECT * is allowed only"),
            ],
        },
        QueryFactsTestCase {
            description: "stars over dynamic pivots in every set-operation branch are exempt",
            dialect: "snowflake",
            query_sql: "SELECT * FROM orders PIVOT(MAX(amount) FOR category IN (ANY))\nUNION ALL\nSELECT * FROM orders PIVOT(MAX(amount) FOR category IN (ANY))",
            select: &["SQBRMODEL102"],
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "only the plain star branch beside a dynamic-pivot branch is reported",
            dialect: "snowflake",
            query_sql: "SELECT * FROM orders PIVOT(MAX(amount) FOR category IN (ANY))\nUNION ALL\nSELECT * FROM (SELECT order_id FROM orders)",
            select: &["SQBRMODEL102"],
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRMODEL102", 3, 8, "SELECT * is allowed only")],
        },
        QueryFactsTestCase {
            description: "a comparison of two literals keeps its source position",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE 3 < 7",
            select: NUMERIC_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION102", 1, 35, "3 < 7")],
        },
        QueryFactsTestCase {
            description: "an anchorless comparison nested in another keeps its own position",
            dialect: "snowflake",
            query_sql: "SELECT order_id FROM orders\nWHERE CASE WHEN 3 = 2 THEN 10 ELSE 20 END = 1",
            select: NUMERIC_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION102", 2, 17, "3 = 2")],
        },
        QueryFactsTestCase {
            description: "a Snowflake LAST_DAY date part compared with an enum column is no enum literal",
            dialect: "snowflake",
            query_sql: "SELECT order_id FROM orders WHERE LAST_DAY(placed_at, 'month') = status",
            select: ENUM_RULE,
            enum_columns: STATUS,
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "DuckDB literal comparisons on separate lines each keep their own position",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders\nWHERE 3 < 7\n  AND 5 > 2",
            select: NUMERIC_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[
                ("SQBRDECLARATION102", 2, 7, "3 < 7"),
                ("SQBRDECLARATION102", 3, 7, "5 > 2"),
            ],
        },
        QueryFactsTestCase {
            description: "Snowflake literal comparisons on separate lines each keep their own position",
            dialect: "snowflake",
            query_sql: "SELECT order_id FROM orders\nWHERE 3 < 7\n  AND 5 > 2",
            select: NUMERIC_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[
                ("SQBRDECLARATION102", 2, 7, "3 < 7"),
                ("SQBRDECLARATION102", 3, 7, "5 > 2"),
            ],
        },
        QueryFactsTestCase {
            description: "unaliased later union branches keep their cast types",
            dialect: "duckdb",
            query_sql: "SELECT CAST(1 AS INTEGER) AS customer_id, CAST('books' AS VARCHAR) AS category, CAST(10.25 AS DECIMAL(12,2)) AS amount\nUNION ALL\nSELECT CAST(1 AS INTEGER), CAST('games' AS VARCHAR), CAST(20.50 AS DECIMAL(12,2))\nUNION ALL\nSELECT CAST(2 AS INTEGER), CAST('books' AS VARCHAR), CAST(7.00 AS DECIMAL(12,2))",
            select: OUTPUT_TYPE_RULE,
            enum_columns: &[],
            columns: json!([{"name": "customer_id", "type": "INTEGER", "type_proven": true}, {"name": "category", "type": "VARCHAR", "type_proven": true}, {"name": "amount", "type": "DECIMAL(12,2)", "type_proven": true}]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "an unaliased later union branch reports its own position",
            dialect: "duckdb",
            query_sql: "SELECT CAST(1 AS INTEGER) AS amount\nUNION ALL\nSELECT CAST(2 AS BIGINT)",
            select: OUTPUT_TYPE_RULE,
            enum_columns: &[],
            columns: json!([{"name": "amount", "type": "INTEGER", "type_proven": true}]),
            expected_faults: &[(
                "SQBRCONTRACT105",
                3,
                8,
                "which is not its declared contract type",
            )],
        },
        QueryFactsTestCase {
            description: "nested parenthesized set operations keep each branch position",
            dialect: "duckdb",
            query_sql: "(SELECT CAST(1 AS INTEGER) AS amount)\nUNION ALL\n((SELECT 2) EXCEPT (SELECT CAST(3 AS INTEGER)))",
            select: OUTPUT_TYPE_RULE,
            enum_columns: &[],
            columns: json!([{"name": "amount", "type": "INTEGER", "type_proven": true}]),
            expected_faults: &[(
                "SQBRCONTRACT105",
                3,
                10,
                "calculated without an outer explicit cast",
            )],
        },
        QueryFactsTestCase {
            description: "an unaliased branch after a subquery-filtered branch keeps its position",
            dialect: "duckdb",
            query_sql: "SELECT CAST(order_id AS INTEGER) AS amount FROM orders WHERE order_id IN (SELECT order_id FROM returns)\nUNION ALL BY NAME\nSELECT CAST(4 AS SMALLINT) AS amount",
            select: OUTPUT_TYPE_RULE,
            enum_columns: &[],
            columns: json!([{"name": "amount", "type": "INTEGER", "type_proven": true}]),
            expected_faults: &[(
                "SQBRCONTRACT105",
                3,
                8,
                "which is not its declared contract type",
            )],
        },
        QueryFactsTestCase {
            description: "unaliased union branches inside a final CTE keep their positions",
            dialect: "duckdb",
            query_sql: "WITH final AS (\n  SELECT CAST(1 AS INTEGER) AS amount\n  UNION ALL\n  SELECT 5 + 1\n)\nSELECT * FROM final",
            select: OUTPUT_TYPE_RULE,
            enum_columns: &[],
            columns: json!([{"name": "amount", "type": "INTEGER", "type_proven": true}]),
            expected_faults: &[(
                "SQBRCONTRACT105",
                4,
                10,
                "calculated without an outer explicit cast",
            )],
        },
        QueryFactsTestCase {
            description: "a BigQuery double-quoted string compared with an enum column, reported unavailable until SQLBuild parses the dialect",
            dialect: "bigquery",
            query_sql: "SELECT order_id FROM orders WHERE status = \"active\"",
            select: ENUM_RULE,
            enum_columns: STATUS,
            columns: json!([]),
            expected_faults: &[("L007", 1, 1, "cannot parse bigquery SQL for built-in rules")],
        },
        QueryFactsTestCase {
            description: "a BigQuery triple-quoted string compared with an enum column, reported unavailable until SQLBuild parses the dialect",
            dialect: "bigquery",
            query_sql: "SELECT order_id FROM orders WHERE status = '''active'''",
            select: ENUM_RULE,
            enum_columns: STATUS,
            columns: json!([]),
            expected_faults: &[("L007", 1, 1, "cannot parse bigquery SQL for built-in rules")],
        },
        QueryFactsTestCase {
            description: "Postgres adjacent string literals compared with an enum column read as one literal",
            dialect: "postgres",
            query_sql: "SELECT order_id FROM orders WHERE status = 'act'\n  'ive'",
            select: ENUM_RULE,
            enum_columns: STATUS,
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION101", 1, 35, "")],
        },
        QueryFactsTestCase {
            description: "a Postgres escape string compared with an enum column",
            dialect: "postgres",
            query_sql: "SELECT order_id FROM orders WHERE status = E'active'",
            select: ENUM_RULE,
            enum_columns: STATUS,
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION101", 1, 35, "")],
        },
        QueryFactsTestCase {
            description: "an interval unit is not an enum column",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE created_at > NOW() - INTERVAL 1 DAY",
            select: ENUM_RULE,
            enum_columns: &["day"],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "a quoted string compared with a column needs a named value",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE status = 'open'",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[(
                "SQBRDECLARATION103",
                1,
                35,
                "unnamed string comparison: status = 'open'",
            )],
        },
        QueryFactsTestCase {
            description: "a list of quoted strings needs a named value",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE status IN ('open', 'closed')",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[(
                "SQBRDECLARATION103",
                1,
                35,
                "unnamed string comparison: status IN",
            )],
        },
        QueryFactsTestCase {
            description: "an empty string is self-explanatory",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE note <> ''",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "a LIKE pattern is not a decision value",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE customer_name LIKE 'A%'",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "an enum column's string is the enum rule's finding alone",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE status = 'open'",
            select: ALL_DECLARATION_RULES,
            enum_columns: STATUS,
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION101", 1, 35, "")],
        },
        QueryFactsTestCase {
            description: "an enum column compared through IN is checked",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE status IN ('open', 'closed')",
            select: ENUM_RULE,
            enum_columns: STATUS,
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION101", 1, 35, "")],
        },
        QueryFactsTestCase {
            description: "a quoted date is the date rule's finding alone",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE order_date >= '2024-01-01'",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[(
                "SQBRDECLARATION104",
                1,
                35,
                "fixed date comparison: order_date >= '2024-01-01'",
            )],
        },
        QueryFactsTestCase {
            description: "a typed DATE literal is a fixed date",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE order_date >= DATE '2024-01-01'",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION104", 1, 35, "fixed date comparison")],
        },
        QueryFactsTestCase {
            description: "a Snowflake typed DATE literal is a fixed date",
            dialect: "snowflake",
            query_sql: "SELECT order_id FROM orders WHERE order_date >= DATE '2024-01-01'",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION104", 1, 35, "fixed date comparison")],
        },
        QueryFactsTestCase {
            description: "a fixed date range through BETWEEN is a fixed date",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE order_date BETWEEN DATE '2024-01-01' AND DATE '2024-12-31'",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION104", 1, 35, "fixed date comparison")],
        },
        QueryFactsTestCase {
            description: "a quoted date cast to a date is a fixed date",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE order_date = CAST('2024-01-01' AS DATE)",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION104", 1, 35, "fixed date comparison")],
        },
        QueryFactsTestCase {
            description: "a timestamp with an offset is a fixed date",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE updated_at < '2024-01-01T00:00:00Z'",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION104", 1, 35, "fixed date comparison")],
        },
        QueryFactsTestCase {
            description: "a list of quoted dates is a fixed date",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE order_date IN ('2024-01-01', '2024-07-01')",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION104", 1, 35, "fixed date comparison")],
        },
        QueryFactsTestCase {
            description: "a relative date through an interval is allowed",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE order_date >= CURRENT_DATE - INTERVAL '7 days'",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "a date format argument is allowed",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE order_date >= STRPTIME(raw_date, '%Y-%m-%d')",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "each branch of a set operation is checked",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE status = 'open'\nUNION ALL\nSELECT order_id FROM returns WHERE status = 'closed'",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[
                ("SQBRDECLARATION103", 1, 35, "status = 'open'"),
                ("SQBRDECLARATION103", 3, 36, "status = 'closed'"),
            ],
        },
        QueryFactsTestCase {
            description: "a subquery in FROM is checked",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM (\n  SELECT order_id FROM orders WHERE status = 'open'\n) AS open_orders",
            select: NAMED_VALUE_RULES,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION103", 2, 37, "status = 'open'")],
        },
        QueryFactsTestCase {
            description: "a DuckDB == comparison keeps its source position",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE amount == 42",
            select: NUMERIC_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION102", 1, 35, "amount == 42")],
        },
        QueryFactsTestCase {
            description: "a parenthesized T-SQL TOP argument is not projection, reported unavailable until SQLBuild parses the dialect",
            dialect: "mssql",
            query_sql: "SELECT TOP (5) amount + 1 AS amount FROM orders",
            select: OUTPUT_TYPE_RULE,
            enum_columns: &[],
            columns: json!([{"name": "amount", "type": "INTEGER", "type_proven": true}]),
            expected_faults: &[("L007", 1, 1, "cannot parse mssql SQL for built-in rules")],
        },
        QueryFactsTestCase {
            description: "a T-SQL TOP PERCENT clause is not projection, reported unavailable until SQLBuild parses the dialect",
            dialect: "mssql",
            query_sql: "SELECT TOP 5 PERCENT amount + 1 AS amount FROM orders",
            select: OUTPUT_TYPE_RULE,
            enum_columns: &[],
            columns: json!([{"name": "amount", "type": "INTEGER", "type_proven": true}]),
            expected_faults: &[("L007", 1, 1, "cannot parse mssql SQL for built-in rules")],
        },
        QueryFactsTestCase {
            description: "a placeholder in relation position still parses",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM @@@orders_table WHERE amount > 7",
            select: NUMERIC_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION102", 1, 44, "amount > 7")],
        },
        QueryFactsTestCase {
            description: "a placeholder name with non-ASCII word characters is replaced whole",
            dialect: "duckdb",
            query_sql: "SELECT order_id FROM orders WHERE amount > @@@seuil_minimé AND amount < 9",
            select: NUMERIC_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRDECLARATION102", 1, 64, "amount < 9")],
        },
        QueryFactsTestCase {
            description: "the parent element copied whole onto each line is flagged at the column",
            dialect: "snowflake",
            query_sql: concat!(
                "SELECT l.value:sku::string AS sku, o.value AS order_json\n",
                orders_flattened!()
            ),
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[(
                "SQBRPERFORMANCE101",
                1,
                36,
                "order_json copies o.value whole onto every row flattened from o.value:lines",
            )],
        },
        QueryFactsTestCase {
            description: "a field read from the parent is fine",
            dialect: "snowflake",
            query_sql: concat!(
                "SELECT o.value:customer_id::string AS customer_id, l.value:sku::string AS sku\n",
                orders_flattened!()
            ),
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "the parent without its flattened child array is fine",
            dialect: "snowflake",
            query_sql: concat!(
                "SELECT OBJECT_DELETE(o.value, 'lines') AS order_json, l.value:sku AS sku\n",
                orders_flattened!()
            ),
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "removing a different key still copies the child array",
            dialect: "snowflake",
            query_sql: concat!(
                "SELECT OBJECT_DELETE(o.value, 'notes') AS order_json\n",
                orders_flattened!()
            ),
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRPERFORMANCE101", 1, 8, "copies o.value whole")],
        },
        QueryFactsTestCase {
            description: "the parent embedded in a built object is flagged",
            dialect: "snowflake",
            query_sql: concat!(
                "SELECT OBJECT_CONSTRUCT('order', o.value, 'sku', l.value:sku) AS line_json\n",
                orders_flattened!()
            ),
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRPERFORMANCE101", 1, 8, "line_json copies o.value whole")],
        },
        QueryFactsTestCase {
            description: "a function that only reads the parent, such as a hash, copies nothing",
            dialect: "snowflake",
            query_sql: concat!(
                "SELECT MD5(TO_VARCHAR(o.value)) AS line_hash, TYPEOF(o.value) AS kind\n",
                orders_flattened!()
            ),
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "the parent serialized to JSON text is still a whole copy",
            dialect: "snowflake",
            query_sql: concat!(
                "SELECT TO_JSON(o.value) AS line_text, TO_CHAR(OBJECT_DELETE(o.value, 'lines')) AS trimmed\n",
                orders_flattened!()
            ),
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRPERFORMANCE101", 1, 8, "line_text copies o.value whole")],
        },
        QueryFactsTestCase {
            description: "the parent cast and wrapped in an array is still a whole copy",
            dialect: "snowflake",
            query_sql: concat!(
                "SELECT ARRAY_CONSTRUCT((o.value::object)) AS line_json\n",
                orders_flattened!()
            ),
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRPERFORMANCE101", 1, 8, "line_json copies o.value whole")],
        },
        QueryFactsTestCase {
            description: "an element no deeper FLATTEN reads is fine",
            dialect: "snowflake",
            query_sql: "SELECT o.value AS order_json FROM __ref(\"raw_orders\") r, LATERAL FLATTEN(input => r.payload:orders) o",
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
        QueryFactsTestCase {
            description: "TABLE(FLATTEN(...)) and GET paths are read the same way",
            dialect: "snowflake",
            query_sql: "SELECT o.value AS order_json\nFROM __ref(\"raw_orders\") r, TABLE(FLATTEN(r.payload:orders)) o, TABLE(FLATTEN(GET(o.value, 'lines'))) l",
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRPERFORMANCE101", 1, 8, "flattened from o.value:lines")],
        },
        QueryFactsTestCase {
            description: "a copy inside a CTE is flagged where it is made",
            dialect: "snowflake",
            query_sql: concat!(
                "WITH lines AS (\n  SELECT o.value AS order_json, l.value AS line_json\n  ",
                orders_flattened!(),
                "\n)\nSELECT line_json FROM lines"
            ),
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[("SQBRPERFORMANCE101", 2, 10, "order_json copies o.value")],
        },
        QueryFactsTestCase {
            description: "the child element itself is not a parent copy",
            dialect: "snowflake",
            query_sql: concat!("SELECT l.value AS line_json\n", orders_flattened!()),
            select: FLATTEN_RULE,
            enum_columns: &[],
            columns: json!([]),
            expected_faults: &[],
        },
    ];
    for test_case in test_cases {
        let faults = helpers::query_facts_faults(&test_case)?;
        let observed: Vec<(&str, u64, u64, &str)> = faults
            .iter()
            .enumerate()
            .map(|(index, (code, line, column, message))| {
                let shown = test_case
                    .expected_faults
                    .get(index)
                    .map(|expected| expected.3)
                    .filter(|fragment| message.contains(fragment))
                    .unwrap_or(message.as_str());
                (code.as_str(), *line, *column, shown)
            })
            .collect();
        assert_eq!(
            observed,
            test_case.expected_faults.to_vec(),
            "{}",
            test_case.description
        );
    }
    Ok(())
}
