use crate::argv::models::{Namespace, Value};

pub fn normalize_selection(
    mut namespace: Namespace,
    mut unknown: Vec<String>,
) -> (Namespace, Vec<String>) {
    let mut select: Vec<Value> = list(&namespace.value("positional_select"));
    if !unknown.is_empty() && !unknown.iter().any(|arg| arg.starts_with('-')) {
        select.extend(unknown.drain(..).map(Value::Str));
    }
    select.extend(list(&namespace.value("select")));
    namespace.set("select", Value::List(select));
    (namespace, unknown)
}
fn list(value: &Value) -> Vec<Value> {
    match value {
        Value::List(items) => items.clone(),
        _ => Vec::new(),
    }
}
