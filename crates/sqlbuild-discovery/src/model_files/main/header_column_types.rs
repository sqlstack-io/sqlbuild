//! A model header's declared column names and types, and the model schema it names.

use sqlbuild_model_config::header_metadata::main::parse_header_metadata::parse_header_metadata;
use sqlbuild_model_config::types::AuthoredNode;
use sqlbuild_sqltext::compiler::models::AuthoredValue;

use crate::model_files::_helpers::header_columns::{
    COLUMNS_KEY, MODEL_SCHEMA_KEY, NULL_VALUE, native_column,
};
use crate::model_files::_helpers::native_nodes::{NativeNode, dict_entries, exactly};
use crate::model_files::models::HeaderColumnTypes;

/// The header's `(name, type)` columns and `model_schema` name; `None` when only Python parses them.
#[must_use]
pub fn header_column_types(
    values: &[(String, AuthoredValue)],
    path: &str,
) -> Option<HeaderColumnTypes> {
    let entries: Vec<(&str, &AuthoredValue)> = dict_entries(values);
    let model_schema: Option<String> =
        match entries.iter().find(|(key, _)| *key == MODEL_SCHEMA_KEY) {
            None => None,
            Some(&(_, AuthoredValue::Null)) => None,
            Some(&(_, value)) => Some(NativeNode::Value(value).text()?),
        };
    let columns = match entries.iter().find(|(key, _)| *key == COLUMNS_KEY) {
        None => Vec::new(),
        Some(&(_, AuthoredValue::Null)) => Vec::new(),
        Some(&(_, value)) => {
            let (metadata, exact) = exactly(|| {
                parse_header_metadata(
                    &NativeNode::Value(value),
                    &NativeNode::Value(&NULL_VALUE),
                    path,
                )
            });
            let parsed = match metadata.columns {
                Ok(parsed) if exact => parsed,
                Ok(_) | Err(_) => return None,
            };
            parsed
                .iter()
                .map(native_column)
                .map(|column| (column.name, column.column_type))
                .collect()
        }
    };
    Some(HeaderColumnTypes {
        columns,
        model_schema,
    })
}
