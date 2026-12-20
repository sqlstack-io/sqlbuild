//! Canonical content addresses and compressed immutable bodies.

use std::collections::BTreeMap;

use dagnet_core::digest::main::sha256_hex::sha256_hex;
use serde_json::Value;

use crate::snapshots::models::SnapshotNode;
use dagnet_core::snapshot::models::{NodeContent, PreparedNode};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::compress::compress;

pub(crate) fn json_bytes(value: &Value) -> Result<Vec<u8>, ControlError> {
    dagnet_core::snapshot::main::canonical_bytes::canonical_bytes(value)
        .map_err(|error| ControlError::Invalid(error.to_string()))
}

pub(crate) fn node_content(node: &SnapshotNode) -> Result<NodeContent<'_>, ControlError> {
    let mut sources: BTreeMap<&'static str, (String, &str)> = BTreeMap::new();
    for (kind, text) in [
        ("raw_sql", &node.raw_sql),
        ("compiled_sql", &node.compiled_sql),
        ("python_source", &node.python_source),
    ] {
        if let Some(text) = text {
            sources.insert(kind, (sha256_hex(text.as_bytes()), text));
        }
    }
    NodeContent::new(&node.kind, &node.definition, sources)
        .map_err(|error| ControlError::Invalid(error.to_string()))
}

pub(crate) fn prepare_node(node: &SnapshotNode) -> Result<PreparedNode, ControlError> {
    let content = node_content(node)?;
    let sources = content
        .sources
        .into_iter()
        .map(|(kind, (hash, text))| Ok((kind, (hash, compress(text.as_bytes())?))))
        .collect::<Result<_, ControlError>>()?;
    Ok(PreparedNode {
        kind: node.kind.clone(),
        hash: sha256_hex(&content.definition),
        definition: compress(&content.definition)?,
        sources,
    })
}
