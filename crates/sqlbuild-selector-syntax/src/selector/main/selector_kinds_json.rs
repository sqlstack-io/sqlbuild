//! The selector kinds as the web UI reads them.

use crate::selector::_helpers::json::quoted;
use crate::selector::constants::SELECTOR_KINDS;

/// Every kind a token may name before `:`, as a JSON array of strings.
pub fn selector_kinds_json() -> String {
    let kinds: Vec<String> = SELECTOR_KINDS.iter().map(|kind| quoted(kind)).collect();
    format!("[{}]", kinds.join(","))
}
