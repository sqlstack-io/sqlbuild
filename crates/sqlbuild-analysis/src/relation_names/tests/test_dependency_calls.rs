//! Every analysis dialect reads a model's dependency calls, such as `FROM __ref("orders")`, as naming no relation, and still names the relations it spells out.

use crate::analysis_route::constants::NATIVE_DIALECTS;
use crate::relation_names::main::extract_relation_names::extract_relation_names;
use crate::relation_names::models::RelationName;
use crate::relation_names::tests::test_types::DependencyCallsTestCase;

#[test]
fn given_a_model_reading_dependency_calls_when_extracting_its_relations_in_each_dialect_then_they_name_none()
 {
    let test_cases = [
        DependencyCallsTestCase {
            description: "a source and two models, each read through its dependency call",
            sql: r#"WITH staged AS (SELECT order_id, customer_id FROM __source("raw_orders")) SELECT c.customer_id, count(s.order_id) AS orders FROM __ref("stg_customers") AS c LEFT JOIN staged AS s ON s.customer_id = c.customer_id JOIN __seed("countries") AS k ON k.code = c.country"#,
            expected_relations: Vec::new(),
        },
        DependencyCallsTestCase {
            description: "a relation spelled out beside a dependency call is still named",
            sql: r#"SELECT o.order_id FROM __ref("stg_orders") AS o JOIN raw.refunds AS r ON r.order_id = o.order_id"#,
            expected_relations: vec![RelationName {
                name: "refunds".to_owned(),
                schema: Some("raw".to_owned()),
                database: None,
            }],
        },
    ];
    for (dialect, _) in NATIVE_DIALECTS {
        for test_case in &test_cases {
            let extracted = extract_relation_names(test_case.sql, Some(dialect))
                .expect("extraction runs")
                .unwrap_or_else(|| panic!("{dialect}: {}: the SQL parses", test_case.description));
            assert_eq!(
                extracted.relations, test_case.expected_relations,
                "{dialect}: {}",
                test_case.description
            );
        }
    }
}
