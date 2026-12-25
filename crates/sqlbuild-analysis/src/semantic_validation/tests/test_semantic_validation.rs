use crate::semantic_validation::main::{validation_json, validations_json};
use crate::semantic_validation::tests::test_types::{
    JoinGroupQualifierTestCase, SemanticValidationBatchTestCase, SemanticValidationTestCase,
};

#[test]
fn given_mixed_validation_requests_when_validating_batch_then_preserves_input_order()
-> Result<(), String> {
    let test_cases = [SemanticValidationBatchTestCase {
        description: "mixed valid and invalid requests retain their input positions",
        request: r#"[
            {
                "sql":"SELECT missing FROM orders",
                "dialect":"generic",
                "schema":{"strict":true,"tables":[{"name":"orders","columns":[{"name":"order_id","type":"INTEGER"}]}]},
                "options":{"check_references":true}
            },
            {
                "sql":"SELECT product_id FROM products",
                "dialect":"generic",
                "schema":{"strict":true,"tables":[{"name":"products","columns":[{"name":"product_id","type":"INTEGER"}]}]},
                "options":{"check_references":true}
            }
        ]"#,
        expected_validity: [false, true],
    }];
    for test_case in &test_cases {
        let response = validations_json(test_case.request)?;
        let results: serde_json::Value =
            serde_json::from_str(&response).map_err(|error| error.to_string())?;

        assert_eq!(
            results[0]["valid"], test_case.expected_validity[0],
            "{}",
            test_case.description
        );
        assert_eq!(
            results[1]["valid"], test_case.expected_validity[1],
            "{}",
            test_case.description
        );
    }
    Ok(())
}

#[test]
fn given_unknown_column_when_validating_then_returns_structured_error() -> Result<(), String> {
    let test_cases = [SemanticValidationTestCase {
        description: "unknown column returns stable native evidence",
        request: r#"{
              "sql":"SELECT missing FROM upstream",
              "dialect":"generic",
              "schema":{"strict":true,"tables":[{"name":"upstream","columns":[{"name":"id","type":"INTEGER"}]}]},
              "options":{}
          }"#,
        expected_complete: true,
    }];
    for test_case in &test_cases {
        let response = validation_json(test_case.request)?;
        let observed_complete = ["\"valid\":false", "\"code\":\"E201\"", "missing"]
            .iter()
            .all(|expected| response.contains(expected));
        assert_eq!(
            observed_complete, test_case.expected_complete,
            "{}",
            test_case.description
        );
    }
    Ok(())
}

#[test]
fn given_valid_nested_clause_columns_when_validating_then_returns_no_errors() -> Result<(), String>
{
    let test_cases = [
        SemanticValidationTestCase {
            description: "QUALIFY accepts directly projected columns in a nested scope",
            request: r#"{
              "sql":"WITH prepared AS (SELECT customer_id, order_id FROM orders), selected AS (SELECT customer_id, order_id FROM prepared QUALIFY ROW_NUMBER() OVER (PARTITION BY customer_id ORDER BY order_id) = 1) SELECT order_id FROM selected",
              "dialect":"snowflake",
              "schema":{"strict":true,"tables":[{"name":"orders","columns":[{"name":"customer_id","type":"INTEGER"},{"name":"order_id","type":"INTEGER"}]}]},
              "options":{"check_references":true}
          }"#,
            expected_complete: true,
        },
        SemanticValidationTestCase {
            description: "JOIN USING compares resolved columns without case sensitivity",
            request: r#"{
              "sql":"WITH eligible AS (SELECT order_id FROM orders) SELECT orders.* FROM orders JOIN eligible USING (order_id)",
              "dialect":"snowflake",
              "schema":{"strict":true,"tables":[{"name":"orders","columns":[{"name":"ORDER_ID","type":"INTEGER"},{"name":"CUSTOMER_ID","type":"INTEGER"}]}]},
              "options":{"check_references":true}
          }"#,
            expected_complete: true,
        },
    ];
    for test_case in &test_cases {
        let response = validation_json(test_case.request)?;
        let observed_complete =
            response.contains("\"valid\":true") && response.contains("\"errors\":[]");
        assert_eq!(
            observed_complete, test_case.expected_complete,
            "{}: {response}",
            test_case.description
        );
    }
    Ok(())
}

#[test]
fn given_an_aliased_join_group_when_validating_then_only_its_own_members_resolve_inside_it()
-> Result<(), String> {
    let test_cases = [
        JoinGroupQualifierTestCase {
            description: "member aliases read in the group's ON",
            dialects: &["duckdb", "postgresql"],
            sql: "SELECT j.order_id FROM (stg_orders AS o JOIN customer_totals AS c ON o.customer_id = c.customer_id) AS j",
            expected_unknown_qualifiers: &[],
        },
        JoinGroupQualifierTestCase {
            description: "members of an unaliased inner group read in the outer group's ON",
            dialects: &["duckdb", "postgresql"],
            sql: "SELECT j.order_id FROM ((stg_orders AS o JOIN customer_totals AS c ON o.customer_id = c.customer_id) \
                  JOIN stg_customers AS d ON d.customer_id = o.customer_id) AS j",
            expected_unknown_qualifiers: &[],
        },
        JoinGroupQualifierTestCase {
            description: "an unknown qualifier in the group's ON",
            dialects: &["duckdb", "postgresql"],
            sql: "SELECT j.order_id FROM (stg_orders AS o JOIN customer_totals AS c ON o.customer_id = x.customer_id) AS j",
            expected_unknown_qualifiers: &[
                "Unknown table or alias 'x' referenced by column 'customer_id'",
            ],
        },
        JoinGroupQualifierTestCase {
            description: "a member of an aliased inner group read in the outer group's ON",
            dialects: &["duckdb", "postgresql"],
            sql: "SELECT j.order_id FROM ((stg_orders AS o JOIN customer_totals AS c ON o.customer_id = c.customer_id) AS k \
                  JOIN stg_customers AS d ON d.customer_id = o.customer_id) AS j",
            expected_unknown_qualifiers: &[
                "Unknown table or alias 'o' referenced by column 'customer_id'",
            ],
        },
        JoinGroupQualifierTestCase {
            description: "a member of the outer group read in an aliased inner group's ON",
            dialects: &["duckdb", "postgresql"],
            sql: "SELECT j.order_id FROM ((stg_orders AS o JOIN customer_totals AS c ON o.customer_id = d.customer_id) AS k \
                  JOIN stg_customers AS d ON d.customer_id = k.customer_id) AS j",
            expected_unknown_qualifiers: &[
                "Unknown table or alias 'd' referenced by column 'customer_id'",
            ],
        },
        JoinGroupQualifierTestCase {
            description: "a member joined later read in an unaliased inner group's ON",
            dialects: &["duckdb", "postgresql"],
            sql: "SELECT j.order_id FROM ((stg_orders AS o JOIN customer_totals AS c ON o.customer_id = d.customer_id) \
                  JOIN stg_customers AS d ON d.customer_id = o.customer_id) AS j",
            expected_unknown_qualifiers: &[
                "Unknown table or alias 'd' referenced by column 'customer_id'",
            ],
        },
        JoinGroupQualifierTestCase {
            description: "a member read inside a subquery in the group that is not lateral",
            dialects: &["postgresql"],
            sql: "SELECT j.order_id FROM (stg_orders AS o JOIN (SELECT o.customer_id AS customer_id) AS s ON TRUE) AS j",
            expected_unknown_qualifiers: &[
                "Unknown table or alias 'o' referenced by column 'customer_id'",
            ],
        },
        JoinGroupQualifierTestCase {
            description: "member aliases read in the group's ON where the engine refuses aliased join groups",
            dialects: &["snowflake", "bigquery", "tsql"],
            sql: "SELECT j.order_id FROM (stg_orders AS o JOIN customer_totals AS c ON o.customer_id = c.customer_id) AS j",
            expected_unknown_qualifiers: &[
                "Unknown table or alias 'o' referenced by column 'customer_id'",
                "Unknown table or alias 'c' referenced by column 'customer_id'",
            ],
        },
    ];
    for test_case in &test_cases {
        for dialect in test_case.dialects {
            let request = serde_json::json!({
                "sql": test_case.sql,
                "dialect": dialect,
                "schema": {"strict": true, "tables": [
                    {"name": "stg_orders", "columns": [{"name": "order_id", "type": "INTEGER"}, {"name": "customer_id", "type": "INTEGER"}]},
                    {"name": "customer_totals", "columns": [{"name": "customer_id", "type": "INTEGER"}, {"name": "total_amount", "type": "INTEGER"}]},
                    {"name": "stg_customers", "columns": [{"name": "customer_id", "type": "INTEGER"}, {"name": "email", "type": "VARCHAR"}]}
                ]},
                "options": {"check_references": true}
            });
            let response: serde_json::Value =
                serde_json::from_str(&validation_json(&request.to_string())?)
                    .map_err(|error| error.to_string())?;
            let unknown_qualifiers: Vec<&str> = response["errors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|error| error["code"] == "E222")
                .filter_map(|error| error["message"].as_str())
                .collect();
            assert_eq!(
                unknown_qualifiers, test_case.expected_unknown_qualifiers,
                "{dialect}: {}",
                test_case.description
            );
        }
    }
    Ok(())
}
