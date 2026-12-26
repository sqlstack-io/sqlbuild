//! Display projections of a declaration: settings safe to show and the cursor type of its selection.

use std::collections::{BTreeMap, BTreeSet};

use dagnet_core::redaction::main::redact_text::redact_text;
use serde_json::Value;

use crate::declarations::constants::{DEFER_SETTING_PREFIX, WITHHELD_SETTING};
use crate::snapshots::models::SnapshotNode;

/// A deferral can name a storage path, so only its presence shows.
pub(crate) fn shown_settings(settings: &BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    settings
        .iter()
        .map(|(name, value)| {
            let shown = match value {
                _ if withheld(name, value) => Value::String(WITHHELD_SETTING.into()),
                Value::String(text) => Value::String(redact_text(text)),
                other => other.clone(),
            };
            (name.clone(), shown)
        })
        .collect()
}

fn withheld(name: &str, value: &Value) -> bool {
    name.starts_with(DEFER_SETTING_PREFIX) && !value.as_str().is_some_and(target_name)
}

/// Target names are TOML bare keys in the project file: letters, digits, `_` and `-`.
fn target_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// The one cursor type of the selected nodes that have a cursor, so a backfill window can be typed.
pub(crate) fn cursor_type(nodes: &BTreeMap<String, SnapshotNode>) -> Option<String> {
    let types: BTreeSet<&str> = nodes
        .values()
        .filter_map(|node| node.definition["config"]["cursor_type"].as_str())
        .collect();
    let mut types = types.into_iter();
    match (types.next(), types.next()) {
        (Some(only), None) => Some(only.to_owned()),
        _ => None,
    }
}
