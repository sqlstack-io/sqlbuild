//! The layered config with inherited repeated-key settings kept only where a keyed write reads them.

use crate::config_values::_helpers::entries::{set_entry, without_entry};
use crate::config_values::constants::{KEYED_WRITE_KEYS, REPEATED_KEY_SETTINGS};
use crate::config_values::models::ConfigNode;
use crate::config_values::types::HostObject;
use crate::types::AuthoredNode;

/// `values` without the repeated-key settings `header` does not set, unless the model merges or deletes and inserts by `unique_key`.
#[must_use]
pub fn kept_repeated_key_settings<H: HostObject>(
    values: Vec<(ConfigNode<H>, ConfigNode<H>)>,
    header: &[(ConfigNode<H>, ConfigNode<H>)],
) -> Vec<(ConfigNode<H>, ConfigNode<H>)> {
    let keys = &KEYED_WRITE_KEYS;
    let is = |(key, text): (&str, &str)| {
        set_entry(&values, key).is_some_and(|value| value.is_text(text))
    };
    let keyed: bool = is(keys.materialized)
        && !is(keys.mode)
        && (is((keys.strategy, keys.merge))
            || (is((keys.strategy, keys.delete_insert))
                && set_entry(&values, keys.unique_key).is_some()));
    if keyed {
        return values;
    }
    REPEATED_KEY_SETTINGS
        .into_iter()
        .filter(|setting| set_entry(header, setting).is_none())
        .fold(values, without_entry)
}
