//! A model header's declared column names and types, and the model schema it names.

use sqlbuild_model_config::header_metadata::main::parse_header_metadata::parse_header_metadata;
use sqlbuild_model_config::types::AuthoredNode;
use sqlbuild_sqltext::compiler::models::AuthoredValue;

use crate::model_files::_helpers::header_columns::{COLUMNS_KEY, NULL_VALUE, native_column};
use crate::model_files::_helpers::native_nodes::{NativeNode, dict_entries, exactly};
use crate::model_files::models::HeaderColumnTypes;

/// The header's `model_schema` key.
const MODEL_SCHEMA_KEY: &str = "model_schema";

/// The header's columns as `(name, type)` and its `model_schema` name, or `None` when they only
/// parse through Python.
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
            let parsed = metadata.columns.ok().filter(|_| exact)?;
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
