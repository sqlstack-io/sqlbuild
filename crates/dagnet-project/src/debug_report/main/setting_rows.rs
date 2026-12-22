use crate::debug_report::constants::{ALIAS_PREFIX_TARGET, ALL_PREFIX_TARGET};
use serde_json::{Value, json};
/// Declared fields with the environment variable each is read from, which pydantic-settings derives from the prefix unless an alias names it.
pub fn setting_rows(class: &Value) -> Vec<Value> {
    let prefix = class["env_prefix"].as_str().unwrap_or_default();
    let case_sensitive = class["case_sensitive"].as_bool().unwrap_or_default();
    let target = class["env_prefix_target"].as_str();
    let alias_prefix = match target {
        Some(ALIAS_PREFIX_TARGET | ALL_PREFIX_TARGET) => prefix,
        _ => "",
    };
    let name_prefix = match target {
        Some(ALIAS_PREFIX_TARGET) => "",
        _ => prefix,
    };
    let mut rows: Vec<Value> = Vec::new();
    for field in class["fields"].as_array().into_iter().flatten() {
        let name = field["name"].as_str().unwrap_or_default();
        let type_name = field["type"].as_str().unwrap_or_default();
        let env = field["alias"].as_str().map_or_else(
            || format!("{name_prefix}{name}"),
            |alias| format!("{alias_prefix}{alias}"),
        );
        rows.push(json!({
            "name": name,
            "alias": field["alias"],
            "type": type_name,
            "required": field["required"],
            "secret": type_name.contains("Secret"),
            "env": if case_sensitive { env } else { env.to_uppercase() },
            "description": field["description"],
            "line": field["line"],
        }));
    }
    rows
}
