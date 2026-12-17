//! Rules for `on_duplicate_keys` and `newest_by`, which settle a key repeated in one batch.

use std::collections::HashSet;

use crate::model_validation::_helpers::config::{
    ConfigView, has_config_value, non_blank_string_check, one_of, python_lower, sorted_values,
    string_sequence,
};
use crate::model_validation::_helpers::incremental::{IncrementalValues, is_non_empty_string_list};
use crate::model_validation::constants::{
    DEDUPE_DUPLICATE_KEYS, DELETE_INSERT_STRATEGY, MERGE_STRATEGY, MICROBATCH_MODE,
    ON_DUPLICATE_KEYS_ACTIONS,
};
use crate::model_validation::types::Check;
use crate::types::{AuthoredNode, NodeKind};

/// Check `on_duplicate_keys` and `newest_by` against the model's strategy and keys.
pub(crate) fn check_repeated_keys<N: AuthoredNode>(
    config: &ConfigView<'_, N>,
    values: &IncrementalValues<N>,
) -> Check {
    let strategy = values.strategy.as_deref();
    if let Some(action) = &values.on_duplicate_keys {
        let text = action.text().filter(|_| action.kind() == NodeKind::Str);
        if !text.as_deref().is_some_and(|text| one_of(text, &ON_DUPLICATE_KEYS_ACTIONS)) {
            return Err(config.error(format!(
                "on_duplicate_keys must be one of: {}",
                sorted_values(&ON_DUPLICATE_KEYS_ACTIONS)
            )));
        }
        let keyed_delete_insert: bool = strategy == Some(DELETE_INSERT_STRATEGY)
            && has_config_value(values.unique_key.as_ref())
            && values.incremental_mode.as_deref() != Some(MICROBATCH_MODE);
        if strategy != Some(MERGE_STRATEGY) && !keyed_delete_insert {
            return Err(config.error(
                "on_duplicate_keys requires incremental_strategy=merge, or delete_insert with \
                 unique_key",
            ));
        }
        if text.as_deref() == Some(DEDUPE_DUPLICATE_KEYS) && values.newest_by.is_none() {
            return Err(config.error(
                "on_duplicate_keys=dedupe requires newest_by: a query's rows have no order, so \
                 newest_by decides which row of a repeated key to keep",
            ));
        }
    }
    let Some(newest_by) = &values.newest_by else {
        return Ok(());
    };
    let valid: bool = if newest_by.kind() == NodeKind::Str {
        non_blank_string_check(newest_by)
    } else {
        is_non_empty_string_list(newest_by) && !newest_by.items().is_empty()
    };
    if !valid {
        return Err(config.error("newest_by must be a column name or a list of column names"));
    }
    if strategy != Some(MERGE_STRATEGY) {
        return Err(config.error("newest_by requires incremental_strategy=merge"));
    }
    let columns: Vec<String> = string_sequence(Some(newest_by));
    let lowered: Vec<String> = columns.iter().map(|column| python_lower(column)).collect();
    if lowered.iter().collect::<HashSet<&String>>().len() != lowered.len() {
        return Err(config.error("newest_by contains duplicate columns"));
    }
    let keys: HashSet<String> = string_sequence(values.unique_key.as_ref())
        .iter()
        .map(|column| python_lower(column))
        .collect();
    match columns.iter().zip(&lowered).find(|(_, lower)| keys.contains(*lower)) {
        Some((column, _)) => Err(config.error(format!(
            "newest_by cannot include unique_key column '{column}'"
        ))),
        None => Ok(()),
    }
}
