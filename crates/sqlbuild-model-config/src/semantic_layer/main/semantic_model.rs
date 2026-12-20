//! Read one MODEL header's `semantic (...)` block and the entities the model inherits.

use crate::errors::ConfigError;
use crate::header_metadata::models::DeclaredKeys;
use crate::semantic_layer::_helpers::block::parsed_block;
use crate::semantic_layer::_helpers::entities::{NaturalKey, inherited_entities};
use crate::semantic_layer::_helpers::text::{Site, non_blank_text};
use crate::semantic_layer::constants::{
    SNAPSHOT_MATERIALIZATION, VALID_FROM_DEFAULT, VALID_TO_DEFAULT,
};
use crate::semantic_layer::models::{SemanticModel, SnapshotNodes};
use crate::types::{AuthoredNode, NodeKind};

/// The model's `semantic (...)` block with the entities its keys and snapshot settings give, or `None` without one.
pub fn semantic_model<N: AuthoredNode>(
    semantic: &N,
    keys: &DeclaredKeys,
    snapshot: SnapshotNodes<&N>,
    (path, model): (&str, &str),
) -> Result<Option<SemanticModel>, ConfigError> {
    if semantic.kind() == NodeKind::Null {
        return Ok(None);
    }
    let site = Site { path };
    let (mut parsed, names) = parsed_block(semantic, site)?;
    parsed.entities = inherited_entities((model, keys), natural_key(snapshot), &names, site)?;
    Ok(Some(parsed))
}

/// A snapshot model's unique key and validity columns, with the snapshot's default column names.
fn natural_key<N: AuthoredNode>(snapshot: SnapshotNodes<&N>) -> Option<NaturalKey> {
    if !snapshot.materialized.is_text(SNAPSHOT_MATERIALIZATION) {
        return None;
    }
    let columns: Vec<String> = match snapshot.unique_key.kind() {
        NodeKind::List | NodeKind::Tuple => snapshot
            .unique_key
            .items()
            .iter()
            .filter_map(non_blank_text)
            .collect(),
        _ => non_blank_text(snapshot.unique_key).into_iter().collect(),
    };
    let column =
        |node: &N, default: &str| non_blank_text(node).unwrap_or_else(|| default.to_owned());
    (!columns.is_empty()).then(|| {
        (
            columns,
            (
                column(snapshot.valid_from_column, VALID_FROM_DEFAULT),
                column(snapshot.valid_to_column, VALID_TO_DEFAULT),
            ),
        )
    })
}
