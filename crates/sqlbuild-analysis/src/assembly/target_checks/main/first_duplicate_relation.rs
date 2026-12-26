//! The first two written relations that name one warehouse relation.

use std::collections::HashMap;

use crate::analysis_route::constants::BIGQUERY_DIALECT;
use crate::analysis_route::main::same_unquoted_name::same_unquoted_name;
use crate::assembly::target_checks::models::{RelationClash, WrittenRelation};

/// The first pair in `relations` that `dialect` resolves to one name; else the first pair whose names differ only in case or quotes.
#[must_use]
pub fn first_duplicate_relation<'a>(
    dialect: Option<&str>,
    relations: &'a [WrittenRelation],
) -> Option<RelationClash<'a>> {
    let mut earlier_by_key: HashMap<String, Vec<&'a WrittenRelation>> = HashMap::new();
    let mut case_only: Option<RelationClash<'a>> = None;
    for written in relations {
        let earlier: &mut Vec<&'a WrittenRelation> = earlier_by_key
            .entry(case_free_name(&written.relation))
            .or_default();
        if let Some(first) = earlier
            .iter()
            .find(|first| same_relation(dialect, &first.relation, &written.relation))
        {
            return Some(RelationClash {
                first,
                second: written,
                case_only: false,
            });
        }
        if let (None, Some(first)) = (case_only, earlier.first()) {
            case_only = Some(RelationClash {
                first,
                second: written,
                case_only: true,
            });
        }
        earlier.push(written);
    }
    case_only
}

/// `relation` in lower case without identifier quotes, as SQLBuild matches tables to models.
fn case_free_name(relation: &str) -> String {
    relation
        .chars()
        .filter(|character| !matches!(character, '"' | '`' | '[' | ']'))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether two relation names are one relation: BigQuery datasets and tables keep their case.
fn same_relation(dialect: Option<&str>, left: &str, right: &str) -> bool {
    if dialect == Some(BIGQUERY_DIALECT) {
        return left == right;
    }
    same_unquoted_name(dialect, left, right)
}
