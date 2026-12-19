//! A run's settings with its cursor window in place of any cursor flags, as the run's command takes them.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::runs::constants::WINDOW_CURSOR_SETTINGS;
use crate::runs::models::RunWindow;

/// `settings` with `window`, when the run has one, as its `start_cursor_*` and `end_cursor_*` settings, replacing every cursor setting `settings` gave.
#[must_use]
pub fn window_settings(
    settings: &BTreeMap<String, Value>,
    window: Option<&RunWindow>,
) -> BTreeMap<String, Value> {
    let mut settings = settings.clone();
    let Some(window) = window else {
        return settings;
    };
    for key in WINDOW_CURSOR_SETTINGS {
        settings.remove(key);
    }
    let (kind, start, end) = match window {
        RunWindow::Timestamp { start, end } => ("ts", start.to_rfc3339(), end.to_rfc3339()),
        RunWindow::Integer { start, end } => ("int", start.to_string(), end.to_string()),
    };
    settings.insert(format!("start_cursor_{kind}"), json!(start));
    settings.insert(format!("end_cursor_{kind}"), json!(end));
    settings
}
