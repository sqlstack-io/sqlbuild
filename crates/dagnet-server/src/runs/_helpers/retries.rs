use dagnet_store::store::errors::ControlError;
use std::collections::BTreeSet;
/// A stored selection, which SQLite returns as text.
pub(crate) fn selection_of(value: &serde_json::Value) -> Result<BTreeSet<String>, ControlError> {
    let parsed = match value {
        serde_json::Value::String(text) => serde_json::from_str(text),
        other => serde_json::from_value(other.clone()),
    };
    parsed.map_err(|error| ControlError::Invalid(format!("stored run selection: {error}")))
}
