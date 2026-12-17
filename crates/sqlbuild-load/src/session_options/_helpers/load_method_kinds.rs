//! Which warehouses' SQLLoad sessions take `load_method`, read from the session schema the pinned SQLLoad publishes.

use serde_json::{Map, Value};

use crate::session_options::constants::{LOAD_METHOD_KEY, SESSION_LOADS};
use crate::session_options::main::session_option_keys::session_option_keys;

/// The warehouses in SQLLoad's session schema `kinds` whose session takes `load_method`.
pub(crate) fn kinds_taking_load_method(kinds: &Map<String, Value>) -> Vec<&str> {
    kinds
        .keys()
        .map(String::as_str)
        .filter(|kind| takes_load_method(kind))
        .collect()
}

/// Whether SQLLoad's session on `kind` takes `load_method` for any kind of load.
pub(crate) fn takes_load_method(kind: &str) -> bool {
    SESSION_LOADS
        .iter()
        .any(|loads| names_load_method(&session_option_keys(kind, loads)))
}

/// Whether `keys` include `load_method`.
fn names_load_method(keys: &[String]) -> bool {
    keys.iter().any(|key| key == LOAD_METHOD_KEY)
}
