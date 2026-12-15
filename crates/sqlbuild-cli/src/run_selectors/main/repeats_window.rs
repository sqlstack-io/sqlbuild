//! Whether a command types the cursor window of the past run it selects from, as a rerun from the UI does.

use std::collections::BTreeMap;

use chrono::DateTime;
use serde_json::Value as Json;
use sqlbuild_orchestration::runs::constants::WINDOW_CURSOR_SETTINGS;

/// Whether `typed` sets a cursor window and each cursor setting names the bound `recorded` holds, a timestamp in any offset.
#[must_use]
pub fn repeats_window(typed: &BTreeMap<String, Json>, recorded: &BTreeMap<String, Json>) -> bool {
    let bound = |settings: &BTreeMap<String, Json>, name: &str| {
        settings.get(name).map(|value| match value {
            Json::String(text) => text.clone(),
            other => other.to_string(),
        })
    };
    let same = |typed: &str, recorded: &str| {
        typed == recorded
            || matches!(
                (DateTime::parse_from_rfc3339(typed), DateTime::parse_from_rfc3339(recorded)),
                (Ok(typed), Ok(recorded)) if typed == recorded
            )
    };
    WINDOW_CURSOR_SETTINGS
        .iter()
        .any(|name| typed.contains_key(*name))
        && WINDOW_CURSOR_SETTINGS.iter().all(|name| {
            match (bound(typed, name), bound(recorded, name)) {
                (None, None) => true,
                (Some(typed), Some(recorded)) => same(&typed, &recorded),
                _ => false,
            }
        })
}
