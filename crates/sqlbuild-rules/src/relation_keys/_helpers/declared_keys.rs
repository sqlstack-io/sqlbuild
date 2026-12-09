//! Unique keys one relation declares through its incremental config and its audits.

use crate::relation_keys::constants::{
    INCREMENTAL_MATERIALIZATION, KEY_PRESERVING_STRATEGIES, KEYED_DELETE_INSERT_STRATEGY,
    MICROBATCH_MODE, NOT_NULL_AUDIT, UNIQUE_AUDIT,
};
use crate::relation_keys::models::{DeclaredKeyColumn, DeclaredRelation};

/// `unique_key` only where the incremental strategy keeps one row per key.
pub(crate) fn trusted_unique_key(relation: &DeclaredRelation) -> Vec<Vec<String>> {
    let strategy: String = relation.incremental_strategy.to_lowercase();
    let trusted: bool = relation.materialized.to_lowercase() == INCREMENTAL_MATERIALIZATION
        && relation.incremental_mode.to_lowercase() != MICROBATCH_MODE
        && KEY_PRESERVING_STRATEGIES.contains(&strategy.as_str())
        && !(strategy == KEYED_DELETE_INSERT_STRATEGY && relation.has_cursor);
    match &relation.unique_key {
        Some(key) if trusted && !key.is_empty() => vec![key.clone()],
        _ => Vec::new(),
    }
}

/// Keys of `unique` audits, on a column or over a model-level `columns` list, whose every column is non-null by audit or `nullable false`.
pub(crate) fn non_null_unique_keys(relation: &DeclaredRelation) -> Vec<Vec<String>> {
    let mut keys: Vec<Vec<String>> = Vec::new();
    let mut not_null: Vec<String> = Vec::new();
    for column in &relation.columns {
        if has_audit(column, UNIQUE_AUDIT) {
            keys.push(vec![column.name.clone()]);
        }
        if has_audit(column, NOT_NULL_AUDIT) || column.not_nullable {
            not_null.push(str::to_lowercase(&column.name));
        }
    }
    for (definition, columns) in &relation.audits {
        if definition == UNIQUE_AUDIT && !columns.is_empty() {
            keys.push(columns.clone());
        } else if definition == NOT_NULL_AUDIT {
            not_null.extend(columns.iter().map(|column| str::to_lowercase(column)));
        }
    }
    keys.retain(|key| {
        key.iter()
            .all(|column| not_null.contains(&str::to_lowercase(column)))
    });
    keys
}

fn has_audit(column: &DeclaredKeyColumn, name: &str) -> bool {
    column.audits.iter().any(|audit| audit == name)
}
