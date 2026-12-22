use std::time::{Duration, Instant};

use crate::semantic_usage::main::semantic_uses::semantic_uses;
use crate::semantic_usage::tests::helpers::tables;
use crate::semantic_usage::tests::test_types::{SemanticUsesTestCase, WideUsesTestCase};
use sqlbuild_sql_walk::direct_uses::models::UsageTable;

#[test]
fn given_model_sql_when_finding_direct_uses_then_reports_each_clause_column_of_a_physical_relation()
{
    let test_cases = [
        SemanticUsesTestCase {
            description: "a qualified join condition reads both relations",
            dialect: "duckdb",
            sql: "SELECT o.order_id FROM orders AS o JOIN customers AS c ON o.customer_id = c.customer_id",
            expected_uses: &[
                ("join_on", "o.customer_id", "orders", "customer_id"),
                ("join_on", "c.customer_id", "customers", "customer_id"),
            ],
        },
        SemanticUsesTestCase {
            description: "a USING column reads every relation, and an unqualified filter the one that has it",
            dialect: "duckdb",
            sql: "SELECT order_id, region FROM orders JOIN customers USING (customer_id) WHERE amount > 1",
            expected_uses: &[
                ("join_using", "customer_id", "orders", "customer_id"),
                ("join_using", "customer_id", "customers", "customer_id"),
                ("where", "amount", "orders", "amount"),
            ],
        },
        SemanticUsesTestCase {
            description: "an unqualified column both relations have names neither",
            dialect: "duckdb",
            sql: "SELECT o.order_id FROM orders AS o JOIN customers AS c ON o.customer_id = c.customer_id WHERE customer_id > 0",
            expected_uses: &[
                ("join_on", "o.customer_id", "orders", "customer_id"),
                ("join_on", "c.customer_id", "customers", "customer_id"),
            ],
        },
        SemanticUsesTestCase {
            description: "a filter inside a CTE reads its relation, and a column read through the CTE is not a use",
            dialect: "duckdb",
            sql: "WITH open_orders AS (SELECT order_id, amount FROM orders WHERE status = 'open') \
                  SELECT o.order_id FROM open_orders AS o WHERE o.amount > 1",
            expected_uses: &[("where", "status", "orders", "status")],
        },
        SemanticUsesTestCase {
            description: "grouping, ordering and window clauses; a QUALIFY on an alias reads nothing",
            dialect: "duckdb",
            sql: "SELECT status, SUM(amount) AS total, \
                  ROW_NUMBER() OVER (PARTITION BY status ORDER BY SUM(amount)) AS position \
                  FROM orders GROUP BY status HAVING SUM(amount) > 0 QUALIFY position = 1 ORDER BY status",
            expected_uses: &[
                ("group_by", "status", "orders", "status"),
                ("having", "amount", "orders", "amount"),
                ("order_by", "status", "orders", "status"),
                ("window_partition_by", "status", "orders", "status"),
                ("window_order_by", "amount", "orders", "amount"),
            ],
        },
        SemanticUsesTestCase {
            description: "a subquery's columns resolve in its own query level",
            dialect: "duckdb",
            sql: "SELECT order_id FROM orders WHERE customer_id IN \
                  (SELECT customer_id FROM customers WHERE region = 'north')",
            expected_uses: &[
                ("where", "customer_id", "orders", "customer_id"),
                ("where", "region", "customers", "region"),
            ],
        },
        SemanticUsesTestCase {
            description: "a derived table's filter reads its relation",
            dialect: "duckdb",
            sql: "SELECT d.order_id FROM (SELECT order_id FROM orders WHERE amount > 1) AS d",
            expected_uses: &[("where", "amount", "orders", "amount")],
        },
        SemanticUsesTestCase {
            description: "a comma after a join keeps every relation of the level",
            dialect: "duckdb",
            sql: "SELECT o.order_id FROM orders AS o JOIN customers AS c ON o.customer_id = c.customer_id, \
                  customers AS k WHERE o.status = 'open' AND k.region = 'north'",
            expected_uses: &[
                ("join_on", "o.customer_id", "orders", "customer_id"),
                ("join_on", "c.customer_id", "customers", "customer_id"),
                ("where", "o.status", "orders", "status"),
                ("where", "k.region", "customers", "region"),
            ],
        },
        SemanticUsesTestCase {
            description: "a join group in parentheses reads its relations and its join condition",
            dialect: "duckdb",
            sql: "SELECT o.order_id FROM (orders AS o JOIN customers AS c ON o.customer_id = c.customer_id) \
                  WHERE region = 'north'",
            expected_uses: &[
                ("join_on", "o.customer_id", "orders", "customer_id"),
                ("join_on", "c.customer_id", "customers", "customer_id"),
                ("where", "region", "customers", "region"),
            ],
        },
        SemanticUsesTestCase {
            description: "a CTE's qualified star and EXCLUDE list only the columns they select",
            dialect: "duckdb",
            sql: "WITH picked AS (SELECT o.* EXCLUDE (amount) FROM orders AS o JOIN customers AS c \
                  ON o.customer_id = c.customer_id) \
                  SELECT p.order_id FROM picked AS p JOIN customers AS k ON p.customer_id = k.customer_id \
                  JOIN orders AS n ON p.order_id = n.order_id WHERE region = 'north' AND amount > 1",
            expected_uses: &[
                ("join_on", "k.customer_id", "customers", "customer_id"),
                ("join_on", "n.order_id", "orders", "order_id"),
                ("where", "region", "customers", "region"),
                ("where", "amount", "orders", "amount"),
                ("join_on", "o.customer_id", "orders", "customer_id"),
                ("join_on", "c.customer_id", "customers", "customer_id"),
            ],
        },
        SemanticUsesTestCase {
            description: "a quoted name resolves the way the dialect resolves it",
            dialect: "snowflake",
            sql: "SELECT ORDER_ID FROM orders WHERE \"STATUS\" = 'open' AND \"amount\" > 1 AND o_x = 1",
            expected_uses: &[("where", "STATUS", "orders", "status")],
        },
        SemanticUsesTestCase {
            description: "a quoted alias and CTE name match their quoted references",
            dialect: "snowflake",
            sql: "WITH \"Open\" AS (SELECT o.order_id FROM orders AS \"o\" WHERE \"o\".status = 'open') \
                  SELECT \"Open\".order_id FROM \"Open\" JOIN customers AS c ON \"Open\".order_id = c.customer_id",
            expected_uses: &[
                ("join_on", "c.customer_id", "customers", "customer_id"),
                ("where", "o.status", "orders", "status"),
            ],
        },
        SemanticUsesTestCase {
            description: "SQL the dialect does not parse has no uses",
            dialect: "duckdb",
            sql: "SELECT FROM WHERE",
            expected_uses: &[],
        },
    ];
    let tables: Vec<UsageTable> = tables();
    for test_case in test_cases {
        let facts = semantic_uses(test_case.sql, test_case.dialect, &tables);
        let observed: Vec<(&str, &str, &str, &str)> = facts
            .iter()
            .map(|fact| {
                (
                    fact.context,
                    fact.expression.as_str(),
                    fact.source_name.as_str(),
                    fact.column.as_str(),
                )
            })
            .collect();
        assert_eq!(
            observed, test_case.expected_uses,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_wide_relations_and_many_unqualified_references_when_finding_direct_uses_then_work_stays_linear()
 {
    let test_cases = [WideUsesTestCase {
        description: "every column of two wide relations grouped by its bare name",
        columns: 4_000,
        expected_uses: 8_000,
        expected_max_duration: Duration::from_secs(2),
    }];
    for test_case in test_cases {
        let names = |prefix: &str| -> Vec<String> {
            (0..test_case.columns)
                .map(|index| format!("{prefix}_{index}"))
                .collect()
        };
        let tables: Vec<UsageTable> = vec![
            UsageTable {
                name: "wide_left".to_owned(),
                columns: names("l"),
            },
            UsageTable {
                name: "wide_right".to_owned(),
                columns: names("r"),
            },
        ];
        let grouped: String = names("l")
            .into_iter()
            .chain(names("r"))
            .collect::<Vec<String>>()
            .join(", ");
        let sql: String = format!("SELECT 1 FROM wide_left, wide_right GROUP BY {grouped}");
        let started = Instant::now();
        let found: usize = semantic_uses(&sql, "duckdb", &tables).len();
        assert_eq!(found, test_case.expected_uses, "{}", test_case.description);
        assert!(
            started.elapsed() < test_case.expected_max_duration,
            "{}: took {:?}",
            test_case.description,
            started.elapsed()
        );
    }
}
