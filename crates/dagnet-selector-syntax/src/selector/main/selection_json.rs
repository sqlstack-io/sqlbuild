//! A selection as the web UI reads it.

use crate::selector::_helpers::json::token_json;
use crate::selector::_helpers::tokens::selection_tokens;

/// `text`'s tokens as JSON, with offsets in the UTF-16 code units JavaScript counts.
pub fn selection_json(text: &str) -> String {
    let tokens: Vec<String> = selection_tokens(text)
        .iter()
        .map(|token| token_json(text, token))
        .collect();
    format!("[{}]", tokens.join(","))
}
