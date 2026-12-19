//! A model header's semantic declarations with the entities its keys give and the columns it declares.

use crate::errors::ConfigError;
use crate::header_metadata::_helpers::declared_keys::declared_keys;
use crate::header_metadata::main::parse_header_metadata::parse_header_metadata;
use crate::header_metadata::models::{DeclaredKeys, ParsedColumn};
use crate::semantic_layer::constants::{
    AUDITS_HEADER_KEY, COLUMNS_HEADER_KEY, KEYS_HEADER_KEY, SEMANTIC_HEADER_KEY,
};
use crate::semantic_layer::main::semantic_model::semantic_model;
use crate::semantic_layer::models::{HeaderSemantics, SnapshotNodes};
use crate::types::{AuthoredNode, NodeKind};

/// The snapshot settings a point-in-time entity is read from, in `SnapshotNodes` order.
const SNAPSHOT_HEADER_KEYS: [&str; 4] = [
    "materialized",
    "unique_key",
    "valid_from_column",
    "valid_to_column",
];

/// The semantics of the header whose entry `key` is `entry(key)`, `null` standing for a missing one; `None` without a `semantic` block.
pub fn header_semantics<N: AuthoredNode>(
    entry: impl Fn(&str) -> Option<N>,
    null: &N,
    (path, model): (&str, &str),
) -> Result<Option<HeaderSemantics>, ConfigError> {
    let read = |key: &str| entry(key).unwrap_or_else(|| null.clone());
    let semantic: N = read(SEMANTIC_HEADER_KEY);
    if semantic.kind() == NodeKind::Null {
        return Ok(None);
    }
    let metadata = parse_header_metadata(&read(COLUMNS_HEADER_KEY), &read(AUDITS_HEADER_KEY), path);
    let columns: Vec<ParsedColumn<N>> = metadata.columns?;
    let keys: DeclaredKeys = declared_keys(&columns, &read(KEYS_HEADER_KEY), (path, "model", &[]))?;
    let [materialized, unique_key, valid_from_column, valid_to_column] =
        SNAPSHOT_HEADER_KEYS.map(read);
    let snapshot = SnapshotNodes {
        materialized: &materialized,
        unique_key: &unique_key,
        valid_from_column: &valid_from_column,
        valid_to_column: &valid_to_column,
    };
    let Some(model_semantics) = semantic_model(&semantic, &keys, snapshot, (path, model))? else {
        return Ok(None);
    };
    Ok(Some(HeaderSemantics {
        model: model_semantics,
        columns: columns
            .iter()
            .map(|column| {
                (
                    column.name.text().unwrap_or_default(),
                    column.column_type.as_ref().and_then(AuthoredNode::text),
                )
            })
            .collect(),
    }))
}
