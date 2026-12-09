//! The name a model-level `unique` or `relationships` audit over `columns` takes by default.

use crate::audits::constants::{COLUMNS_ARGUMENT, RELATIONSHIPS_AUDIT, UNIQUE_AUDIT};
use crate::audits::models::ArgumentValue;

/// `<audit>__<a>__<b>` for a built-in key audit passing `columns [a, b]`.
#[must_use]
pub fn key_audit_name(
    (definition_name, builtin): (&str, bool),
    arguments: &[(String, ArgumentValue)],
) -> Option<String> {
    if !builtin || ![UNIQUE_AUDIT, RELATIONSHIPS_AUDIT].contains(&definition_name) {
        return None;
    }
    let (_, ArgumentValue::List(items) | ArgumentValue::Tuple(items)) = arguments
        .iter()
        .find(|(name, _)| name == COLUMNS_ARGUMENT)?
    else {
        return None;
    };
    let mut name: String = definition_name.to_owned();
    for item in items {
        let ArgumentValue::Text(column) = item else {
            return None;
        };
        name.push_str("__");
        name.push_str(column);
    }
    Some(name)
}
