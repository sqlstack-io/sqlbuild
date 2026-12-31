//! Validate and content-address a successful compile before holding a database write lock.

use std::collections::BTreeMap;

use dagnet_core::digest::main::sha256_hex::sha256_hex;

use crate::snapshots::_helpers::content::{json_bytes, prepare_node};
use crate::snapshots::constants::SNAPSHOT_DOCUMENT_KINDS;
use crate::snapshots::main::publication::stored_document::stored_document;
use crate::snapshots::models::SnapshotInput;
use dagnet_core::snapshot::models::{PreparedNode, PreparedSnapshot};
use dagnet_store::store::errors::ControlError;

pub(crate) fn prepare_snapshot<'a>(
    input: &SnapshotInput,
    documents: impl IntoIterator<Item = (&'a String, &'a serde_json::Value)>,
) -> Result<PreparedSnapshot, ControlError> {
    if input.target.trim().is_empty()
        || input.environment_hash.is_empty()
        || input.generation <= 0
        || input
            .nodes
            .iter()
            .any(|(key, node)| key.is_empty() || node.kind.is_empty())
    {
        return Err(ControlError::Invalid(
            "target, environment, positive generation, and named nodes are required".into(),
        ));
    }
    let mut nodes: BTreeMap<String, PreparedNode> = BTreeMap::new();
    for (key, node) in &input.nodes {
        nodes.insert(key.clone(), prepare_node(node)?);
    }
    let hashes: BTreeMap<String, String> = nodes
        .iter()
        .map(|(key, node)| (key.clone(), node.hash.clone()))
        .collect();
    let documents = prepare_documents(documents)?;
    let document_hashes: BTreeMap<_, _> = documents
        .iter()
        .map(|(kind, (hash, _))| (kind, hash))
        .collect();
    let manifest_digest = sha256_hex(&json_bytes(&serde_json::json!({
        "nodes": hashes, "documents": document_hashes, "environment_hash": input.environment_hash,
        "image_id": input.image_id, "target": input.target, "sqb_version": input.sqb_version,
        "git_revision": input.git_revision, "git_dirty": input.git_dirty, "git_author": input.git_author,
    }))?);
    Ok(PreparedSnapshot {
        nodes,
        documents,
        manifest_digest,
    })
}

/// Each input document serialized and compressed by kind.
fn prepare_documents<'a>(
    values: impl IntoIterator<Item = (&'a String, &'a serde_json::Value)>,
) -> Result<BTreeMap<String, (String, Vec<u8>)>, ControlError> {
    let mut documents: BTreeMap<String, (String, Vec<u8>)> = BTreeMap::new();
    for (kind, value) in values {
        if !SNAPSHOT_DOCUMENT_KINDS.contains(&kind.as_str()) {
            return Err(ControlError::Invalid(format!(
                "unknown snapshot document {kind}"
            )));
        }
        documents.insert(kind.clone(), stored_document(value)?);
    }
    Ok(documents)
}
