use crate::planner_fixtures::main::star_keys::star_keys;
use crate::planner_fixtures::models::{FixtureColumn, FixtureStarRelation};
use crate::planner_fixtures::tests::test_types::StarKeysTestCase;

fn relation(name: &str, columns: &[&str]) -> FixtureStarRelation {
    FixtureStarRelation {
        key: ("source".to_owned(), name.to_owned()),
        columns: columns
            .iter()
            .map(|column| FixtureColumn {
                name: (*column).to_owned(),
                folded_name: (*column).to_owned(),
                sql_type: None,
                nullable: None,
            })
            .collect(),
        authoritative: true,
    }
}

#[test]
fn given_star_projections_when_resolving_star_keys_then_returns_relations_a_star_takes_whole() {
    let test_cases = [
        StarKeysTestCase {
            description: "bare star over one source",
            sql: r#"SELECT * FROM __source("raw_orders")"#,
            expected_names: &["raw_orders"],
        },
        StarKeysTestCase {
            description: "qualified star takes only its alias",
            sql: r#"SELECT o.*, c.name FROM __source("raw_orders") AS o JOIN __source("raw_customers") AS c ON o.customer_id = c.customer_id"#,
            expected_names: &["raw_orders"],
        },
        StarKeysTestCase {
            description: "bare star over a join takes both sides",
            sql: r#"SELECT * FROM __source("raw_orders") AS o JOIN __source("raw_customers") AS c ON o.customer_id = c.customer_id"#,
            expected_names: &["raw_orders", "raw_customers"],
        },
        StarKeysTestCase {
            description: "qualified star through a star CTE",
            sql: r#"WITH s AS (SELECT * FROM __source("raw_orders")) SELECT s.* FROM s"#,
            expected_names: &["raw_orders"],
        },
        StarKeysTestCase {
            description: "star over a CTE of named columns takes no source whole",
            sql: r#"WITH s AS (SELECT order_id FROM __source("raw_orders")) SELECT * FROM s"#,
            expected_names: &[],
        },
        StarKeysTestCase {
            description: "star only inside a CTE is not in the output",
            sql: r#"WITH s AS (SELECT * FROM __source("raw_orders")) SELECT order_id FROM s"#,
            expected_names: &[],
        },
        StarKeysTestCase {
            description: "star in a set operation's second branch",
            sql: r#"SELECT order_id FROM __source("raw_orders") UNION ALL SELECT * FROM __source("raw_customers")"#,
            expected_names: &["raw_customers"],
        },
        StarKeysTestCase {
            description: "star through a derived table",
            sql: r#"SELECT * FROM (SELECT * FROM __source("raw_customers")) AS d"#,
            expected_names: &["raw_customers"],
        },
        StarKeysTestCase {
            description: "CTE named like a source shadows it",
            sql: r#"WITH raw_orders AS (SELECT customer_id FROM __source("raw_customers")) SELECT * FROM raw_orders"#,
            expected_names: &[],
        },
        StarKeysTestCase {
            description: "unparseable SQL takes nothing",
            sql: r#"SELECT * FROM FROM __source("raw_orders")"#,
            expected_names: &[],
        },
    ];
    let relations = [
        relation("raw_orders", &["order_id", "customer_id"]),
        relation("raw_customers", &["customer_id", "name"]),
    ];
    for test_case in test_cases {
        let names: Vec<String> = star_keys(test_case.sql, &relations, Some("duckdb"), None)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        assert_eq!(names, test_case.expected_names, "{}", test_case.description);
    }
}
