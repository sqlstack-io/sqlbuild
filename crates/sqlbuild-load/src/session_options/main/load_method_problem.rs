//! Whether a warehouse connection may set `load_method`: only where the pinned SQLLoad's session takes it, read from the schema it publishes, so no list of those warehouses is kept here.

use serde_json::{Map, Value};
use sqlload::adapters::session::main::session_options_schema::session_options_schema;

use crate::session_options::constants::{LOAD_METHOD_KEY, SESSION_LOADS};
use crate::session_options::main::session_option_keys::session_option_keys;

/// Why an `adapter` connection setting `keys` can't take its `load_method`, or `None` when it sets none or SQLLoad's session on `adapter` takes it.
pub fn load_method_problem(adapter: &str, keys: &[&str]) -> Option<String> {
    if !keys.contains(&LOAD_METHOD_KEY) {
        return None;
    }
    if takes_load_method(adapter) {
        return None;
    }
    let schema: Value = session_options_schema();
    let taking: Vec<&str> = schema["properties"]
        .as_object()
        .map(kinds_taking_load_method)
        .unwrap_or_default();
    let why: String = if schema["properties"][adapter].is_null() {
        format!("SQLBuild doesn't load into {adapter}")
    } else {
        format!("SQLLoad picks each table's route on {adapter} itself, and `sqb plan` shows it")
    };
    Some(format!(
        "{LOAD_METHOD_KEY} is only for {} connections; {why}. Remove {LOAD_METHOD_KEY}",
        taking.join(" and ")
    ))
}

/// The warehouses in SQLLoad's session schema `kinds` whose session takes `load_method`.
fn kinds_taking_load_method(kinds: &Map<String, Value>) -> Vec<&str> {
    kinds
        .keys()
        .map(String::as_str)
        .filter(|kind| takes_load_method(kind))
        .collect()
}

/// Whether SQLLoad's session on `kind` takes `load_method` for any kind of load.
fn takes_load_method(kind: &str) -> bool {
    SESSION_LOADS
        .iter()
        .any(|loads| names_load_method(&session_option_keys(kind, loads)))
}

/// Whether `keys` include `load_method`.
fn names_load_method(keys: &[String]) -> bool {
    keys.iter().any(|key| key == LOAD_METHOD_KEY)
}
