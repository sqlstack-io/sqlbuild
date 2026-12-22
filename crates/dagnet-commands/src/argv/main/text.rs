use crate::argv::models::{Namespace, Value};
pub fn text(namespace: &Namespace, name: &str) -> Option<String> {
    match namespace.get(name) {
        Some(Value::Str(text) | Value::Path(text)) => Some(text.clone()),
        _ => None,
    }
}
