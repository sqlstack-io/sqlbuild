//! The name a model-level `unique` or `relationships` audit over `columns` takes by default.

use crate::audits::_helpers::rendering::listed;
use crate::audits::constants::{
    COLUMNS_ARGUMENT, FIELDS_ARGUMENT, RELATIONSHIPS_AUDIT, RELATIONSHIPS_TARGET_ARGUMENT,
    UNIQUE_AUDIT,
};
use crate::audits::models::ArgumentValue;

/// `unique__<columns>`, or `relationships__<columns>__<target>[__<fields>]`, for `columns [...]`.
#[must_use]
pub fn key_audit_name(
    (definition_name, builtin): (&str, bool),
    arguments: &[(String, ArgumentValue)],
) -> Option<String> {
    if !builtin || ![UNIQUE_AUDIT, RELATIONSHIPS_AUDIT].contains(&definition_name) {
        return None;
    }
    let columns: Vec<&str> = listed(arguments, COLUMNS_ARGUMENT)?;
    let mut parts: Vec<&str> = vec![definition_name];
    parts.extend(&columns);
    if definition_name == RELATIONSHIPS_AUDIT {
        if let Some((_, ArgumentValue::Text(target))) = arguments
            .iter()
            .find(|(name, _)| name == RELATIONSHIPS_TARGET_ARGUMENT)
        {
            parts.extend(target.split(['"', '\'']).skip(1).step_by(2));
        }
        if let Some(fields) = listed(arguments, FIELDS_ARGUMENT)
            && !fields
                .iter()
                .zip(&columns)
                .all(|(field, column)| field.eq_ignore_ascii_case(column))
        {
            parts.extend(fields);
        }
    }
    Some(parts.join("__"))
}
