//! Scope inherited `newest_by` and `on_duplicate_keys` the way SQLLoad scopes a source's.

use crate::config_values::main::config_entry::config_entry;
use crate::model_config_build::_helpers::checks::key_text;
use crate::model_config_build::_helpers::layers::Entries;
use crate::model_config_build::constants::{
    INCREMENTAL_MATERIALIZATION, MATERIALIZED_KEY, MERGE_STRATEGY, REPEATED_KEY_SETTINGS,
    STRATEGY_KEY,
};
use crate::config_values::types::HostObject;
use crate::types::AuthoredNode;

/// `values` without the inherited repeated-key settings that do not apply to this model.
///
/// A `[defaults]` or `[path_defaults]` value applies to merge models only, and a model that sets
/// one of the pair itself drops the other it would inherit.
pub(crate) fn scoped_repeated_keys<H: HostObject>(values: Entries<H>, own: &[String]) -> Entries<H> {
    let merges: bool = config_entry(&values, MATERIALIZED_KEY)
        .is_some_and(|value| value.is_text(INCREMENTAL_MATERIALIZATION))
        && config_entry(&values, STRATEGY_KEY).is_some_and(|value| value.is_text(MERGE_STRATEGY));
    let sets_own: bool = REPEATED_KEY_SETTINGS
        .iter()
        .any(|key| own.iter().any(|name| name == key));
    values
        .into_iter()
        .filter(|(key, _)| {
            let Some(name) = key_text(key) else {
                return true;
            };
            if !REPEATED_KEY_SETTINGS.contains(&name.as_str()) || own.contains(&name) {
                return true;
            }
            merges && !sets_own
        })
        .collect()
}
