use crate::argv::models::{Namespace, Value};
pub fn flag(namespace: &Namespace, name: &str) -> bool {
    namespace.get(name) == Some(&Value::Bool(true))
}
