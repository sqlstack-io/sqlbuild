//! Content-addressed nodes and documents. Hosts supply their own node and source kinds.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::snapshot::main::canonical_bytes::canonical_bytes;

/// Canonical identity is shared by publication and worker verification; only publication compresses.
#[derive(Debug)]
pub struct NodeContent<'a> {
    pub definition: Vec<u8>,
    pub sources: BTreeMap<&'static str, (String, &'a str)>,
}

impl<'a> NodeContent<'a> {
    /// Bind a node's metadata to source fingerprints without embedding display text.
    pub fn new(
        kind: &str,
        metadata: &Value,
        sources: BTreeMap<&'static str, (String, &'a str)>,
    ) -> serde_json::Result<Self> {
        let source_hashes: BTreeMap<_, _> = sources
            .iter()
            .map(|(kind, (hash, _))| (*kind, hash))
            .collect();
        let definition = canonical_bytes(
            &serde_json::json!({"kind": kind, "definition": metadata, "sources": source_hashes}),
        )?;
        Ok(Self {
            definition,
            sources,
        })
    }
}

/// One compiled node with its fingerprint, compressed metadata and source references.
#[derive(Debug)]
pub struct PreparedNode {
    pub kind: String,
    pub hash: String,
    pub definition: Vec<u8>,
    pub sources: BTreeMap<&'static str, (String, Vec<u8>)>,
}

/// Nodes by qualified name and documents by kind, including declarations.
#[derive(Debug)]
pub struct PreparedSnapshot {
    pub nodes: BTreeMap<String, PreparedNode>,
    pub documents: BTreeMap<String, (String, Vec<u8>)>,
    pub manifest_digest: String,
}

impl PreparedSnapshot {
    /// Distinct definitions, source texts and documents, each indexed by fingerprint.
    #[must_use]
    pub fn bodies(&self) -> [BTreeMap<&str, &[u8]>; 3] {
        let mut bodies: [BTreeMap<&str, &[u8]>; 3] = Default::default();
        for node in self.nodes.values() {
            bodies[0].insert(&node.hash, &node.definition);
            for (hash, body) in node.sources.values() {
                bodies[1].insert(hash, body);
            }
        }
        for (hash, body) in self.documents.values() {
            bodies[2].insert(hash, body);
        }
        bodies
    }
}
