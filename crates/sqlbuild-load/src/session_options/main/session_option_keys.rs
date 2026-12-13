//! The keys of a warehouse connection a SQLLoad session takes for a kind of load, read from the schema the pinned SQLLoad publishes, so no list of them is kept here.

use serde_json::Value;
use sqlload::adapters::session::main::session_options_schema::session_options_schema;

use crate::session_options::constants::{APPLIES_TO, DEFINITIONS_PREFIX};

/// The keys of an `adapter` connection SQLLoad's session takes for `loads` (`sources` for a `load:`, `python_tables` for a `@loader`), in the schema's order; none for an adapter SQLLoad has no session for.
pub fn session_option_keys(adapter: &str, loads: &str) -> Vec<String> {
    let schema: Value = session_options_schema();
    let options: Option<&Value> = schema["properties"][adapter]["$ref"]
        .as_str()
        .and_then(|reference| reference.strip_prefix(DEFINITIONS_PREFIX))
        .map(|name| &schema["$defs"][name]["properties"]);
    let Some(Value::Object(options)) = options else {
        return Vec::new();
    };
    options
        .iter()
        .filter(|(_, option)| {
            option[APPLIES_TO]
                .as_array()
                .is_some_and(|applies| applies.contains(&Value::from(loads)))
        })
        .map(|(key, _)| key.clone())
        .collect()
}
