//! Declared fields with the environment variable each is read from, which pydantic-settings derives from the prefix unless an alias names it.

use dagnet_project::debug_report::main::setting_rows;
use serde_json::Value;

/// Declared fields with the environment variable each is read from, which pydantic-settings derives from the prefix unless an alias names it.
#[inline]
pub fn setting_rows(class: &Value) -> Vec<Value> {
    setting_rows::setting_rows(class)
}
