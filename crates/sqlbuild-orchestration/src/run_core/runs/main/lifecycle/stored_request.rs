//! `stored_request`: `request` as its run row stores it: the request, and `rewrite_history` when its own frozen inputs rewrite history.

use crate::run_core::runs::types::RunHost;
use serde_json::{Value, json};

/// `request` as its run row stores it: the request, and `rewrite_history` when its own frozen inputs rewrite history.
pub(crate) fn stored_request<H: RunHost>(request: &H::Request) -> Value {
    let mut stored: Value = json!(request);
    if H::rewrites_own_history(request)
        && let Value::Object(fields) = &mut stored
    {
        fields.insert("rewrite_history".to_owned(), Value::Bool(true));
    }
    stored
}
