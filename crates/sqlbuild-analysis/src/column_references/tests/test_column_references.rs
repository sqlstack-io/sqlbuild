use crate::column_references::tests::helpers::{analyze, count, slices, strings};
use crate::column_references::tests::test_types::ColumnReferenceTestCase;
use serde_json::Value;

#[test]
fn given_column_uses_when_analyzing_then_reports_rename_sites() -> Result<(), String> {
    let test_cases = [
        ColumnReferenceTestCase {
            description: "qualified and unqualified uses across clauses",
            dialect: "duckdb",
            sql: "SELECT f.amount, SUM(amount) AS total FROM orders_fact f \
                  JOIN customers c ON c.order_id = f.order_id WHERE amount > 0 GROUP BY f.amount",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &["amount", "amount", "amount", "amount"],
            expected_scopes: &["root", "root", "root", "root"],
            expected_bare_projections: 1,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "same-named column of another relation is not the target",
            dialect: "duckdb",
            sql: "SELECT c.amount FROM customers c JOIN orders_fact f ON c.order_id = f.order_id",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "pass-through inside a CTE is reported in the CTE scope",
            dialect: "duckdb",
            sql: "WITH x AS (SELECT amount FROM orders_fact) SELECT amount FROM x",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &["amount"],
            expected_scopes: &["cte:x"],
            expected_bare_projections: 1,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "a star CTE over the target makes its column a target too",
            dialect: "duckdb",
            sql: "WITH x AS (SELECT * FROM orders_fact) SELECT x.amount AS a FROM x",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &["amount"],
            expected_scopes: &["root"],
            expected_bare_projections: 0,
            expected_aliases: &["a"],
            expected_star_scopes: &["cte:x"],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "a USING join on the column is reported",
            dialect: "duckdb",
            sql: "SELECT order_id FROM orders_fact JOIN customers USING (amount)",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 1,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "a lambda parameter named like the column shadows it in the body",
            dialect: "duckdb",
            sql: "SELECT list_filter([amount], amount -> amount > 0) AS kept, \
                  list_filter([1], lambda amount: amount > 0) AS other FROM orders_fact",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &["amount"],
            expected_scopes: &["root"],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "output scopes report aliased and bare projections of every branch",
            dialect: "duckdb",
            sql: "WITH fixture AS (SELECT 1 AS amount UNION ALL SELECT 2 AS amount) \
                  SELECT amount FROM orders_fact",
            output_ctes: &["fixture", "root"],
            expected_parsed: true,
            expected_names: &["amount"],
            expected_scopes: &["root"],
            expected_bare_projections: 1,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &["amount", "amount"],
            expected_outputs: 3,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "a later set-operation branch does not name the output",
            dialect: "duckdb",
            sql: "SELECT amount FROM customers UNION ALL SELECT amount FROM orders_fact",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &["amount"],
            expected_scopes: &["root"],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "the first branch of a nested set operation names the output",
            dialect: "duckdb",
            sql: "(SELECT amount FROM orders_fact EXCEPT SELECT amount FROM orders_fact) \
                  UNION ALL SELECT * FROM orders_fact",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &["amount", "amount"],
            expected_scopes: &["root", "root"],
            expected_bare_projections: 1,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "a star in a later branch does not pass the column through",
            dialect: "duckdb",
            sql: "WITH x AS (SELECT 1 AS order_id, 2 AS amount UNION ALL SELECT * FROM orders_fact) \
                  SELECT * FROM customers UNION ALL SELECT * FROM orders_fact",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "a nested UNNEST's alias list owns the column it names",
            dialect: "duckdb",
            sql: "SELECT o.order_id FROM orders_fact o WHERE EXISTS (SELECT 1 FROM UNNEST([1, 2]) AS u(amount) WHERE amount > 0)",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "a table function's alias list owns the column it names",
            dialect: "duckdb",
            sql: "SELECT o.order_id FROM orders_fact o WHERE EXISTS (SELECT 1 FROM range(3) AS r(amount) WHERE amount > 0)",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "a qualified column of an UNNEST alias list is not the target",
            dialect: "duckdb",
            sql: "SELECT o.order_id, u.amount AS ua FROM orders_fact o, UNNEST([1, 2]) AS u(amount)",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "a nested VALUES alias list owns the column it names",
            dialect: "duckdb",
            sql: "SELECT o.order_id FROM orders_fact o WHERE EXISTS (SELECT 1 FROM (VALUES (1)) AS v(amount) WHERE amount > 0)",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "an UNNEST alias names its one value column",
            dialect: "bigquery",
            sql: "SELECT o.order_id FROM orders_fact o WHERE EXISTS (SELECT 1 FROM UNNEST([1, 2]) AS amount WHERE amount > 0)",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "an UNNEST value column beside the target is ambiguous",
            dialect: "bigquery",
            sql: "SELECT o.order_id, amount FROM orders_fact o, UNNEST([1, 2]) AS amount",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 1,
        },
        ColumnReferenceTestCase {
            description: "a LATERAL VIEW column beside the target is ambiguous",
            dialect: "databricks",
            sql: "SELECT o.order_id FROM orders_fact o LATERAL VIEW EXPLODE(array(1, 2)) e AS amount WHERE amount > 0",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 1,
        },
        ColumnReferenceTestCase {
            description: "a SQL Server VALUES alias list owns the column it names",
            dialect: "tsql",
            sql: "SELECT o.order_id FROM orders_fact o WHERE EXISTS (SELECT 1 FROM (VALUES (1)) AS v(amount) WHERE amount > 0)",
            output_ctes: &[],
            expected_parsed: true,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
        ColumnReferenceTestCase {
            description: "unparseable SQL reports that it was not analysed",
            dialect: "duckdb",
            sql: "SELECT FROM WHERE (",
            output_ctes: &[],
            expected_parsed: false,
            expected_names: &[],
            expected_scopes: &[],
            expected_bare_projections: 0,
            expected_aliases: &[],
            expected_star_scopes: &[],
            expected_joins: 0,
            expected_output_aliases: &[],
            expected_outputs: 0,
            expected_unresolved: 0,
        },
    ];
    for test_case in &test_cases {
        let response: Value = analyze(test_case.sql, test_case.dialect, test_case.output_ctes)?;
        let references: &Value = &response["references"];
        let projections: Vec<&Value> = references
            .as_array()
            .map(|items| items.iter().map(|item| &item["projection"]).collect())
            .unwrap_or_default();
        let bare: usize = projections
            .iter()
            .filter(|projection| projection.is_object() && projection["alias"].is_null())
            .count();
        let aliases: Vec<String> = projections
            .iter()
            .filter_map(|projection| projection["alias"].as_str().map(str::to_string))
            .collect();
        assert_eq!(
            response["parsed"], test_case.expected_parsed,
            "{}",
            test_case.description
        );
        assert_eq!(
            slices(test_case.sql, references, "nameStart", "nameEnd"),
            test_case.expected_names,
            "{}",
            test_case.description
        );
        assert_eq!(
            strings(references, "scope"),
            test_case.expected_scopes,
            "{}",
            test_case.description
        );
        assert_eq!(
            bare, test_case.expected_bare_projections,
            "{}",
            test_case.description
        );
        assert_eq!(
            aliases, test_case.expected_aliases,
            "{}",
            test_case.description
        );
        assert_eq!(
            strings(&response["stars"], "scope"),
            test_case.expected_star_scopes,
            "{}",
            test_case.description
        );
        assert_eq!(
            count(&response["joins"]),
            test_case.expected_joins,
            "{}",
            test_case.description
        );
        assert_eq!(
            slices(
                test_case.sql,
                &response["outputs"],
                "aliasStart",
                "aliasEnd"
            ),
            test_case.expected_output_aliases,
            "{}",
            test_case.description
        );
        assert_eq!(
            count(&response["outputs"]),
            test_case.expected_outputs,
            "{}",
            test_case.description
        );
        assert_eq!(
            count(&response["unresolved"]),
            test_case.expected_unresolved,
            "{}",
            test_case.description
        );
    }
    Ok(())
}
