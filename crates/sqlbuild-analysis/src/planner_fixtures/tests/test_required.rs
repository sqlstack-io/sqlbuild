use std::collections::{HashMap, HashSet};

use crate::planner_fixtures::main::align_columns::align_columns;
use crate::planner_fixtures::main::required_columns::required_columns;
use crate::planner_fixtures::models::{
    AlignmentInput, FixtureColumn, FixtureReadCache, FixtureReadKey, FixtureReadModel,
    FixtureReadReference, FixtureReadSchemas, FixtureStarRelation,
};
use crate::planner_fixtures::tests::helpers::column;
use crate::planner_fixtures::tests::test_types::{
    RequiredColumnsTestCase, ValueKeywordReadTestCase,
};
use crate::required_columns::models::ColumnRead;

#[test]
fn given_star_and_differently_cased_reads_when_requiring_then_each_column_is_required_once() {
    let test_cases = [
        RequiredColumnsTestCase {
            description: "upper-case reads through a star import",
            reads: &["ORDER_ID", "STATUS"],
            star: true,
            expected_required: &["ORDER_ID", "STATUS", "customer_id"],
            expected_completed: &[1, 2],
        },
        RequiredColumnsTestCase {
            description: "same-case reads through a star import",
            reads: &["order_id", "status"],
            star: true,
            expected_required: &["order_id", "status", "customer_id"],
            expected_completed: &[1, 2],
        },
        RequiredColumnsTestCase {
            description: "upper-case reads without a star",
            reads: &["ORDER_ID", "STATUS", "Status"],
            star: false,
            expected_required: &["ORDER_ID", "STATUS"],
            expected_completed: &[2],
        },
    ];
    let key = ("source".to_owned(), "orders".to_owned());
    let metadata = vec![
        column("order_id", "VARCHAR", true),
        column("customer_id", "VARCHAR", true),
        column("status", "VARCHAR", true),
    ];
    let keys = HashSet::from([key.clone()]);
    let authoritative = HashMap::from([(
        key.clone(),
        metadata
            .iter()
            .map(|column| column.folded_name.clone())
            .collect::<HashSet<_>>(),
    )]);
    let relations = [FixtureStarRelation {
        key: key.clone(),
        columns: metadata.clone(),
        authoritative: true,
    }];
    for test_case in test_cases {
        let models = [FixtureReadModel {
            name: "orders_report".into(),
            key: FixtureReadKey {
                sql: String::new(),
                references: Vec::new(),
                dialect: Some("snowflake".into()),
            },
            high_confidence: test_case
                .reads
                .iter()
                .map(|name| ColumnRead {
                    resource_type: key.0.clone(),
                    resource_name: key.1.clone(),
                    column_name: (*name).into(),
                    value_keyword: false,
                })
                .collect(),
            stars: test_case.star.then(|| key.clone()).into_iter().collect(),
        }];
        let (_, result) = required_columns(
            FixtureReadCache::default(),
            &models,
            FixtureReadSchemas {
                keys: &keys,
                authoritative: &authoritative,
                relations: &relations,
            },
        );
        let requirements = result.expect(test_case.description);
        let required = &requirements.columns[0].1;
        let names: Vec<&str> = required.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(
            names, test_case.expected_required,
            "{}",
            test_case.description
        );
        let supplied = [FixtureColumn {
            name: "order_id".into(),
            folded_name: "order_id".into(),
            sql_type: None,
            nullable: None,
        }];
        let alignment = align_columns(
            "mock source 'orders'",
            AlignmentInput {
                supplied: &supplied,
                metadata: &metadata,
                required,
                star: test_case.star,
                typed_nulls: false,
            },
        );
        assert_eq!(
            alignment.completed.as_deref(),
            Some(test_case.expected_completed),
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_bare_value_keyword_when_requiring_then_only_a_declared_column_of_that_name_is_required()
{
    let test_cases = [
        ValueKeywordReadTestCase {
            description: "a source that declares user needs it for a WHERE read",
            sql: r#"SELECT order_id FROM __source("raw_orders") WHERE user IS NULL"#,
            authoritative: true,
            expected_required: &["user", "order_id"],
        },
        ValueKeywordReadTestCase {
            description: "a source with unknown columns reads user as the session user",
            sql: r#"SELECT order_id FROM __source("raw_orders") WHERE user IS NULL"#,
            authoritative: false,
            expected_required: &["order_id"],
        },
        ValueKeywordReadTestCase {
            description: "a value keyword the source does not declare stays a value",
            sql: r#"SELECT order_id, current_date AS run_on FROM __source("raw_orders")"#,
            authoritative: true,
            expected_required: &["order_id"],
        },
    ];
    let key = ("source".to_owned(), "raw_orders".to_owned());
    let keys = HashSet::from([key.clone()]);
    for test_case in test_cases {
        let authoritative = if test_case.authoritative {
            HashMap::from([(
                key.clone(),
                HashSet::from(["order_id".to_owned(), "user".to_owned()]),
            )])
        } else {
            HashMap::new()
        };
        let models = [FixtureReadModel {
            name: "orders_report".into(),
            key: FixtureReadKey {
                sql: test_case.sql.into(),
                references: vec![FixtureReadReference {
                    kind: "source".into(),
                    name: "raw_orders".into(),
                    package: None,
                    argument_count: None,
                }],
                dialect: Some("duckdb".into()),
            },
            high_confidence: Vec::new(),
            stars: Vec::new(),
        }];
        let (_, result) = required_columns(
            FixtureReadCache::default(),
            &models,
            FixtureReadSchemas {
                keys: &keys,
                authoritative: &authoritative,
                relations: &[],
            },
        );
        let requirements = result.expect(test_case.description);
        let names: Vec<&str> = requirements
            .columns
            .iter()
            .flat_map(|(_, required)| required.iter().map(|column| column.name.as_str()))
            .collect();
        assert_eq!(
            names, test_case.expected_required,
            "{}",
            test_case.description
        );
    }
}
