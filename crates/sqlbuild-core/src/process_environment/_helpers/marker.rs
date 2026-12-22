//! Parse an env file marker.

use serde_json::Value;

use std::ffi::OsString;

use dagnet_project::debug_report::models::EnvFileMarker;

fn names(value: &Value, key: &str) -> Option<Vec<String>> {
    value
        .get(key)?
        .as_array()?
        .iter()
        .map(|name| name.as_str().map(str::to_owned))
        .collect()
}

fn optional_text(value: &Value, key: &str) -> Option<Option<String>> {
    match value.get(key)? {
        Value::Null => Some(None),
        Value::String(text) => Some(Some(text.clone())),
        _ => None,
    }
}

/// The marker `text` holds, `None` when it is absent or malformed.
pub(crate) fn parsed_marker(text: Option<OsString>) -> Option<EnvFileMarker> {
    let text: String = match text?.into_string() {
        Ok(text) => text,
        Err(_not_unicode) => return None,
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(_malformed) => return None,
    };
    Some(EnvFileMarker {
        project_dir: value.get("project_dir")?.as_str()?.to_owned(),
        target: optional_text(&value, "target")?,
        path: optional_text(&value, "path")?,
        loaded: value.get("loaded")?.as_bool()?,
        modified: optional_text(&value, "modified")?,
        names: names(&value, "names")?,
        differing: names(&value, "differing")?,
    })
}
