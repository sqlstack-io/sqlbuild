//! Snapshot publication rows: each table's rows go in a few statements of bounded size, however many nodes there are.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use uuid::Uuid;

use crate::snapshots::models::{PreparedNode, PreparedSnapshot};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// The compressed bodies `nodes` and `documents` reference, by hash, for each of `BODY_TABLES`: node definitions, source texts and documents.
pub(crate) fn snapshot_bodies<'a>(
    nodes: &'a BTreeMap<String, PreparedNode>,
    documents: &'a BTreeMap<String, (String, Vec<u8>)>,
) -> [BTreeMap<&'a str, &'a [u8]>; 3] {
    let mut bodies: [BTreeMap<&str, &[u8]>; 3] = Default::default();
    for node in nodes.values() {
        bodies[0].insert(&node.hash, &node.definition);
        for (hash, body) in node.sources.values() {
            bodies[1].insert(hash, body);
        }
    }
    for (hash, body) in documents.values() {
        bodies[2].insert(hash, body);
    }
    bodies
}

/// Node and source membership depends only on the input, so encode it before taking the writer.
pub(crate) struct Membership {
    nodes: Vec<String>,
    sources: Vec<String>,
}

pub(crate) fn membership(nodes: &BTreeMap<String, PreparedNode>) -> Membership {
    let mut node_rows: Vec<Value> = Vec::with_capacity(nodes.len());
    let mut source_rows: Vec<Value> = Vec::new();
    for (key, node) in nodes {
        for (kind, (hash, _)) in &node.sources {
            source_rows.push(json!({"node_key": key, "kind": kind, "text_hash": hash}));
        }
        node_rows.push(json!({"node_key": key, "node_kind": node.kind, "node_hash": node.hash}));
    }
    Membership {
        nodes: encode_rows(node_rows),
        sources: encode_rows(source_rows),
    }
}

fn encode_rows(rows: Vec<Value>) -> Vec<String> {
    ControlTransaction::json_chunks(rows)
        .into_iter()
        .map(|chunk| Value::Array(chunk).to_string())
        .collect()
}

/// Changes still depend on the generation current under the writer lock.
pub(crate) async fn store_contents(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    (prepared, membership): (&PreparedSnapshot, Membership),
    previous: &BTreeMap<String, String>,
) -> Result<ControlTransaction, ControlError> {
    let transaction = insert_rows(
        transaction,
        snapshot_id,
        (
            "sqb_snapshot_nodes",
            &[
                ("node_key", "TEXT"),
                ("node_kind", "TEXT"),
                ("node_hash", "TEXT"),
            ],
        ),
        membership.nodes,
    )
    .await?;
    let transaction = insert_rows(
        transaction,
        snapshot_id,
        (
            "sqb_snapshot_sources",
            &[
                ("node_key", "TEXT"),
                ("kind", "TEXT"),
                ("text_hash", "TEXT"),
            ],
        ),
        membership.sources,
    )
    .await?;
    let transaction = store_documents(transaction, snapshot_id, &prepared.documents).await?;
    store_changes(transaction, snapshot_id, previous, &prepared.hashes).await
}

/// Store which document of each kind `snapshot_id` has.
async fn store_documents(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    documents: &BTreeMap<String, (String, Vec<u8>)>,
) -> Result<ControlTransaction, ControlError> {
    let rows: Vec<Value> = documents
        .iter()
        .map(|(kind, (hash, _))| json!({"kind": kind, "document_hash": hash}))
        .collect();
    insert_rows(
        transaction,
        snapshot_id,
        (
            "sqb_snapshot_documents",
            &[("kind", "TEXT"), ("document_hash", "TEXT")],
        ),
        encode_rows(rows),
    )
    .await
}

async fn store_changes(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    previous: &BTreeMap<String, String>,
    hashes: &BTreeMap<String, String>,
) -> Result<ControlTransaction, ControlError> {
    let keys: BTreeSet<&String> = previous.keys().chain(hashes.keys()).collect();
    let rows: Vec<Value> = keys
        .into_iter()
        .filter_map(|key| {
            let (before, after) = (previous.get(key), hashes.get(key));
            let change_kind = match (before, after) {
                _ if before == after => return None,
                (None, _) => "added",
                (_, None) => "removed",
                _ => "changed",
            };
            Some((key, change_kind, before, after))
        })
        .enumerate()
        .map(|(sequence, (key, change_kind, before, after))| {
            json!({
                "change_seq": sequence,
                "change_kind": change_kind,
                "subject_key": key,
                "before_hash": before,
                "after_hash": after,
            })
        })
        .collect();
    insert_rows(
        transaction,
        snapshot_id,
        (
            "sqb_snapshot_changes",
            &[
                ("change_seq", "BIGINT"),
                ("change_kind", "TEXT"),
                ("subject_key", "TEXT"),
                ("before_hash", "TEXT"),
                ("after_hash", "TEXT"),
            ],
        ),
        encode_rows(rows),
    )
    .await
}

/// Insert `rows`, objects of `columns` with their PostgreSQL types, into `table` for `snapshot_id`.
async fn insert_rows(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    (table, columns): (&str, &[(&str, &str)]),
    rows: Vec<String>,
) -> Result<ControlTransaction, ControlError> {
    if rows.is_empty() {
        return Ok(transaction);
    }
    let source = transaction.json_rows("$2", columns);
    let names: Vec<&str> = columns.iter().map(|(column, _)| *column).collect();
    let selected: Vec<String> = names.iter().map(|column| format!("j.{column}")).collect();
    let statement = format!(
        "INSERT INTO {table} (snapshot_id, {}) SELECT $1, {} FROM {source}",
        names.join(", "),
        selected.join(", ")
    );
    let mut transaction = transaction;
    for chunk in rows {
        (transaction, _) = query(
            transaction,
            &statement,
            vec![Parameter::Id(snapshot_id), Parameter::Text(chunk)],
        )
        .await?;
    }
    Ok(transaction)
}
