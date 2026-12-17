//! The calls a SQLLoad session on each warehouse needs, read from the pinned SQLLoad, so SQLBuild keeps no list of them.

use serde_json::Value;
use sqlload::adapters::session::main::session_calls::session_calls as published_calls;

/// The calls SQLLoad asks of an `adapter` session, as it names them: those it cannot load without, then each that enables a route; none for an adapter SQLLoad has no session for.
pub fn session_calls(adapter: &str) -> Vec<String> {
    let published: Value = published_calls();
    let calls: &Value = &published[adapter];
    let required = calls["required"].as_array().into_iter().flatten();
    let required = required.filter_map(Value::as_str).map(str::to_owned);
    let optional = calls["optional"].as_object().into_iter().flatten();
    required
        .chain(optional.map(|(call, _)| call.clone()))
        .collect()
}
