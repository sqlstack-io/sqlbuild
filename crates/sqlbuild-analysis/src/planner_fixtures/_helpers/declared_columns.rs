//! Whether a fixture relation declares a column.

use crate::planner_fixtures::models::FixtureStarRelation;

/// True when `relations` declares `folded` as a column of `key`, contract or not.
pub(crate) fn declares(
    relations: &[FixtureStarRelation],
    key: &(String, String),
    folded: &str,
) -> bool {
    relations
        .iter()
        .any(|relation| &relation.key == key && has_column(relation, folded))
}

fn has_column(relation: &FixtureStarRelation, folded: &str) -> bool {
    relation
        .columns
        .iter()
        .any(|column| column.folded_name == folded)
}
