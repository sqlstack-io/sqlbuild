//! A model's semantic declarations read from its native header values.

use sqlbuild_model_config::errors::ConfigError;
use sqlbuild_model_config::semantic_layer::main::header_semantics::header_semantics;
use sqlbuild_model_config::semantic_layer::models::HeaderSemantics;
use sqlbuild_sqltext::compiler::models::AuthoredValue;

use crate::model_files::_helpers::header_columns::NULL_VALUE;
use crate::model_files::_helpers::native_nodes::{NativeNode, dict_entries};

/// The semantics of the header `values` of `model` at `path`; `None` without a `semantic` block.
pub fn native_header_semantics(
    values: &[(String, AuthoredValue)],
    (path, model): (&str, &str),
) -> Result<Option<HeaderSemantics>, ConfigError> {
    let entries: Vec<(&str, &AuthoredValue)> = dict_entries(values);
    let entry = |key: &str| {
        entries
            .iter()
            .find(|(name, _)| *name == key)
            .map(|&(_, value)| NativeNode::Value(value))
    };
    header_semantics(entry, &NativeNode::Value(&NULL_VALUE), (path, model))
}
