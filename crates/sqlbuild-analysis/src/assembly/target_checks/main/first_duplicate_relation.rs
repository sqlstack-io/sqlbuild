//! The first two written relations that name one warehouse relation.

use std::collections::HashMap;

use crate::analysis_route::constants::BIGQUERY_DIALECT;
use crate::analysis_route::main::same_unquoted_name::same_unquoted_name;
use crate::assembly::target_checks::models::WrittenRelation;

/// The earlier and the later of the first pair in `relations` that `dialect` resolves to one name.
#[must_use]
pub fn first_duplicate_relation<'a>(
    dialect: Option<&str>,
    relations: &'a [WrittenRelation],
) -> Option<(&'a WrittenRelation, &'a WrittenRelation)> {
    let mut earlier_by_key: HashMap<String, Vec<&'a WrittenRelation>> = HashMap::new();
    for written in relations {
        let earlier: &mut Vec<&'a WrittenRelation> = earlier_by_key
            .entry(written.relation.to_lowercase())
            .or_default();
        if let Some(first) = earlier
            .iter()
            .find(|first| same_relation(dialect, &first.relation, &written.relation))
        {
            return Some((first, written));
        }
        earlier.push(written);
    }
    None
}

/// Whether two relation names are one relation: BigQuery datasets and tables keep their case.
fn same_relation(dialect: Option<&str>, left: &str, right: &str) -> bool {
    if dialect == Some(BIGQUERY_DIALECT) {
        return left == right;
    }
    same_unquoted_name(dialect, left, right)
}
