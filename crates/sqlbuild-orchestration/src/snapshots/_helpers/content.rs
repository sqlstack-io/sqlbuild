//! Canonical content addresses and compressed immutable bodies.

use std::collections::BTreeMap;

use serde_json::Value;
use sqlbuild_recall::records::main::sha256_hex::sha256_hex;

use crate::snapshots::models::{NodeContent, PreparedNode, SnapshotNode};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::compress::compress;

fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(values) => {
            let sorted: BTreeMap<_, _> = values
                .iter()
                .map(|(key, value)| (key.clone(), canonical(value)))
                .collect();
            Value::Object(sorted.into_iter().collect())
        }
        Value::Array(values) => Value::Array(values.iter().map(canonical).collect()),
        _ => value.clone(),
    }
}

pub(crate) fn json_bytes(value: &Value) -> Result<Vec<u8>, ControlError> {
    serde_json::to_vec(&canonical(value)).map_err(|error| ControlError::Invalid(error.to_string()))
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
    let source_hashes: BTreeMap<_, _> = sources
        .iter()
        .map(|(kind, (hash, _))| (*kind, hash))
        .collect();
    let definition = json_bytes(
        &serde_json::json!({"kind": node.kind, "definition": node.definition, "sources": source_hashes}),
    )?;
    Ok(NodeContent {
        definition,
        sources,
    })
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
