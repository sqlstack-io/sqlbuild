//! The column names a model's native header values declare.

use sqlbuild_model_config::header_metadata::main::parse_header_metadata::parse_header_metadata;
use sqlbuild_model_config::header_metadata::models::ParsedColumn;
use sqlbuild_model_config::types::AuthoredNode;
use sqlbuild_sqltext::compiler::models::AuthoredValue;

use crate::model_files::_helpers::header_columns::{COLUMNS_KEY, NULL_VALUE};
use crate::model_files::_helpers::native_nodes::{NativeNode, dict_entries};

/// The name of `column`, unless it is not text.
fn column_name(column: &ParsedColumn<NativeNode<'_>>) -> Option<String> {
    column.name.text()
}

/// The columns the header `values` of the model at `path` declare, empty when they declare none or fail to parse.
#[must_use]
pub fn native_declared_columns(values: &[(String, AuthoredValue)], path: &str) -> Vec<String> {
    let Some(&(_, columns)) = dict_entries(values)
        .iter()
        .find(|(key, _)| *key == COLUMNS_KEY)
    else {
        return Vec::new();
    };
    let null: NativeNode<'_> = NativeNode::Value(&NULL_VALUE);
    let Ok(parsed) = parse_header_metadata(&NativeNode::Value(columns), &null, path).columns else {
        return Vec::new();
    };
    parsed.iter().filter_map(column_name).collect()
}
