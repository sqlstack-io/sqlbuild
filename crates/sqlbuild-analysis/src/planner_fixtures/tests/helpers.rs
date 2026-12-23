use std::collections::{HashMap, HashSet};

use crate::planner_fixtures::models::{FixtureColumn, FixtureStarRelation};
use crate::planner_fixtures::models::{FixtureReadKey, FixtureReadReference};
use crate::planner_fixtures::models::{FixtureTypeModel, FixtureTypeProjection, FixtureTypeRead};

pub(super) fn type_model() -> FixtureTypeModel {
    FixtureTypeModel {
        key: ("model".into(), "combined".into()),
        projections: vec![FixtureTypeProjection {
            output_column: "id".into(),
            upstream: vec![
                FixtureTypeRead {
                    key: ("source".into(), "orders".into()),
                    column: "order_id".into(),
                },
                FixtureTypeRead {
                    key: ("source".into(), "customers".into()),
                    column: "customer_id".into(),
                },
            ],
        }],
    }
}

pub(super) fn column(name: &str, sql_type: &str, nullable: bool) -> FixtureColumn {
    FixtureColumn {
        name: name.into(),
        folded_name: name.into(),
        sql_type: Some(sql_type.into()),
        nullable: Some(nullable),
    }
}

/// A read cache key over one `orders` source reference.
pub(super) fn source_read_key(sql: &str) -> FixtureReadKey {
    FixtureReadKey {
        sql: sql.to_owned(),
        references: vec![FixtureReadReference {
            kind: "source".into(),
            name: "orders".into(),
            package: None,
            argument_count: None,
        }],
        dialect: Some("duckdb".into()),
    }
}

/// `raw_orders` declaring `order_id` and `user`, as its contract would.
pub(super) fn declares_order_id_and_user() -> HashMap<(String, String), HashSet<String>> {
    HashMap::from([(
        ("source".to_owned(), "raw_orders".to_owned()),
        HashSet::from(["order_id".to_owned(), "user".to_owned()]),
    )])
}

/// A source relation named `name` with `columns`, its contract declaring them.
pub(super) fn relation(name: &str, columns: &[&str]) -> FixtureStarRelation {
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
