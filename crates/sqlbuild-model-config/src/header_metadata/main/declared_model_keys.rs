//! A model's primary and foreign keys from its parsed columns and its `keys` block.

use crate::errors::ConfigError;
use crate::header_metadata::_helpers::declared_keys::declared_keys;
use crate::header_metadata::models::{DeclaredKeys, ParsedColumn};
use crate::types::AuthoredNode;

/// The keys the model at `path` declares in `columns` and its `keys` block.
pub fn declared_model_keys<N: AuthoredNode>(
    columns: &[ParsedColumn<N>],
    keys: &N,
    path: &str,
) -> Result<DeclaredKeys, ConfigError> {
    declared_keys(columns, keys, (path, "model", &[]))
}
