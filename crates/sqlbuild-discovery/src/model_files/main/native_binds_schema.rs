//! Whether a model's native header values bind it to a SCHEMA declaration.

use sqlbuild_sqltext::compiler::models::AuthoredValue;

use crate::model_files::_helpers::native_nodes::dict_entries;

/// Whether the header `values` set `key` to a value, such as `model_schema user_shape`.
#[must_use]
pub fn native_binds_schema(values: &[(String, AuthoredValue)], key: &str) -> bool {
    dict_entries(values)
        .iter()
        .any(|(name, value)| *name == key && **value != AuthoredValue::Null)
}
