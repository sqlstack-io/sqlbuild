use crate::semantic_usage::main::semantic_uses::semantic_uses;
use crate::semantic_usage::models::UsageTable;
use crate::semantic_usage::tests::test_types::SemanticUsesTestCase;

fn tables() -> Vec<UsageTable> {
    let table = |name: &str, columns: &[&str]| UsageTable {
        name: name.to_owned(),
        columns: columns.iter().map(|column| (*column).to_owned()).collect(),
    };
    vec![
        table("orders", &["order_id", "customer_id", "status", "amount"]),
        table("customers", &["customer_id", "region"]),
    ]
}

#[test]
fn given_model_sql_when_finding_direct_uses_then_reports_each_clause_column_of_a_physical_relation()
{
    let test_cases = [
        SemanticUsesTestCase {
            description: "a qualified join condition reads both relations",
            sql: "SELECT o.order_id FROM orders AS o JOIN customers AS c ON o.customer_id = c.customer_id",
            expected: &[
                ("join_on", "o.customer_id", "orders", "customer_id"),
                ("join_on", "c.customer_id", "customers", "customer_id"),
            ],
        },
        SemanticUsesTestCase {
            description: "a USING column reads every relation, and an unqualified filter the one that has it",
            sql: "SELECT order_id, region FROM orders JOIN customers USING (customer_id) WHERE amount > 1",
            expected: &[
                ("join_using", "customer_id", "orders", "customer_id"),
                ("join_using", "customer_id", "customers", "customer_id"),
                ("where", "amount", "orders", "amount"),
            ],
        },
        SemanticUsesTestCase {
            description: "an unqualified column both relations have names neither",
            sql: "SELECT o.order_id FROM orders AS o JOIN customers AS c ON o.customer_id = c.customer_id WHERE customer_id > 0",
            expected: &[
                ("join_on", "o.customer_id", "orders", "customer_id"),
                ("join_on", "c.customer_id", "customers", "customer_id"),
            ],
        },
        SemanticUsesTestCase {
            description: "a filter inside a CTE reads its relation, and a column read through the CTE is not a use",
            sql: "WITH open_orders AS (SELECT order_id, amount FROM orders WHERE status = 'open') \
                  SELECT o.order_id FROM open_orders AS o WHERE o.amount > 1",
            expected: &[("where", "status", "orders", "status")],
        },
        SemanticUsesTestCase {
            description: "grouping, ordering and window clauses; a QUALIFY on an alias reads nothing",
            sql: "SELECT status, SUM(amount) AS total, \
                  ROW_NUMBER() OVER (PARTITION BY status ORDER BY SUM(amount)) AS position \
                  FROM orders GROUP BY status HAVING SUM(amount) > 0 QUALIFY position = 1 ORDER BY status",
            expected: &[
                ("group_by", "status", "orders", "status"),
                ("having", "amount", "orders", "amount"),
                ("order_by", "status", "orders", "status"),
                ("window_partition_by", "status", "orders", "status"),
                ("window_order_by", "amount", "orders", "amount"),
            ],
        },
        SemanticUsesTestCase {
            description: "a subquery's columns resolve in its own query level",
            sql: "SELECT order_id FROM orders WHERE customer_id IN \
                  (SELECT customer_id FROM customers WHERE region = 'north')",
            expected: &[
                ("where", "customer_id", "orders", "customer_id"),
                ("where", "region", "customers", "region"),
            ],
        },
        SemanticUsesTestCase {
            description: "a derived table's filter reads its relation",
            sql: "SELECT d.order_id FROM (SELECT order_id FROM orders WHERE amount > 1) AS d",
            expected: &[("where", "amount", "orders", "amount")],
        },
        SemanticUsesTestCase {
            description: "SQL the dialect does not parse has no uses",
            sql: "SELECT FROM WHERE",
            expected: &[],
        },
    ];
    let tables: Vec<UsageTable> = tables();
    for test_case in test_cases {
        let observed: Vec<(&str, String, String, String)> =
            semantic_uses(test_case.sql, "duckdb", &tables)
                .into_iter()
                .map(|fact| (fact.context, fact.expression, fact.source_name, fact.column))
                .collect();
        let expected: Vec<(&str, String, String, String)> = test_case
            .expected
            .iter()
            .map(|(context, expression, source, column)| {
                (
                    *context,
                    (*expression).to_owned(),
                    (*source).to_owned(),
                    (*column).to_owned(),
                )
            })
            .collect();
        assert_eq!(observed, expected, "{}", test_case.description);
    }
}
