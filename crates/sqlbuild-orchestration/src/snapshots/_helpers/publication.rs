//! Immutable body inserts shared by snapshot publication: each table's rows go in a few statements of bounded size, however many nodes there are.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::snapshots::constants::PUBLICATION_STATEMENT_BYTES;
use crate::snapshots::models::PreparedNode;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// Store `nodes` for `snapshot_id`. A node whose hash the current snapshot `previous` already has keeps its stored definition and source texts, since its hash covers them, so their bodies aren't sent again.
pub(crate) async fn store_nodes(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    nodes: BTreeMap<String, PreparedNode>,
    previous: &BTreeMap<String, String>,
) -> Result<ControlTransaction, ControlError> {
    let stored: BTreeSet<&String> = previous.values().collect();
    let mut definitions: BTreeMap<String, String> = BTreeMap::new();
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    let mut node_rows: Vec<Value> = Vec::with_capacity(nodes.len());
    let mut source_rows: Vec<Value> = Vec::new();
    for (key, node) in nodes {
        let unstored = !stored.contains(&node.hash);
        for (kind, (hash, body)) in node.sources {
            source_rows.push(json!({"node_key": key, "kind": kind, "text_hash": hash}));
            if unstored {
                texts.entry(hash).or_insert_with(|| hex_text(&body));
            }
        }
        node_rows.push(json!({"node_key": key, "node_kind": node.kind, "node_hash": node.hash}));
        if unstored {
            definitions
                .entry(node.hash)
                .or_insert_with(|| hex_text(&node.definition));
        }
    }
    let transaction = insert_bodies(
        transaction,
        ("sqb_node_definitions", "node_hash"),
        definitions,
    )
    .await?;
    let transaction = insert_bodies(transaction, ("sqb_source_texts", "text_hash"), texts).await?;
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
        node_rows,
    )
    .await?;
    insert_rows(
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
        source_rows,
    )
    .await
}

pub(crate) async fn store_changes(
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
        rows,
    )
    .await
}

/// Store each hash's compressed body unless the store already holds it.
async fn insert_bodies(
    transaction: ControlTransaction,
    (table, hash_column): (&str, &str),
    bodies: BTreeMap<String, String>,
) -> Result<ControlTransaction, ControlError> {
    if bodies.is_empty() {
        return Ok(transaction);
    }
    let rows: Vec<Value> = bodies
        .into_iter()
        .map(|(hash, body)| json!({"hash": hash, "body": body}))
        .collect();
    let source = json_rows(&transaction, "$1", &[("hash", "TEXT"), ("body", "TEXT")]);
    let body = transaction.unhex_value("j.body");
    let statement = format!(
        "INSERT INTO {table} ({hash_column}, body) SELECT j.hash, {body} FROM {source} WHERE true \
         ON CONFLICT DO NOTHING"
    );
    let mut transaction = transaction;
    for chunk in byte_chunks(rows) {
        (transaction, _) = query(
            transaction,
            &statement,
            vec![Parameter::Json(Value::Array(chunk))],
        )
        .await?;
    }
    Ok(transaction)
}

/// Insert `rows`, objects of `columns` with their PostgreSQL types, into `table` for `snapshot_id`.
async fn insert_rows(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    (table, columns): (&str, &[(&str, &str)]),
    rows: Vec<Value>,
) -> Result<ControlTransaction, ControlError> {
    if rows.is_empty() {
        return Ok(transaction);
    }
    let source = json_rows(&transaction, "$2", columns);
    let names: Vec<&str> = columns.iter().map(|(column, _)| *column).collect();
    let selected: Vec<String> = names.iter().map(|column| format!("j.{column}")).collect();
    let statement = format!(
        "INSERT INTO {table} (snapshot_id, {}) SELECT $1, {} FROM {source}",
        names.join(", "),
        selected.join(", ")
    );
    let mut transaction = transaction;
    for chunk in byte_chunks(rows) {
        (transaction, _) = query(
            transaction,
            &statement,
            vec![
                Parameter::Id(snapshot_id),
                Parameter::Json(Value::Array(chunk)),
            ],
        )
        .await?;
    }
    Ok(transaction)
}

/// The rows of the JSON array `parameter` as a table `j` of `columns`, each with its PostgreSQL type.
fn json_rows(
    transaction: &ControlTransaction,
    parameter: &str,
    columns: &[(&str, &str)],
) -> String {
    if transaction.is_postgres() {
        let typed: Vec<String> = columns
            .iter()
            .map(|(column, kind)| format!("{column} {kind}"))
            .collect();
        format!(
            "jsonb_to_recordset(CAST({parameter} AS JSONB)) AS j({})",
            typed.join(", ")
        )
    } else {
        let extracted: Vec<String> = columns
            .iter()
            .map(|(column, _)| format!("json_extract(value, '$.{column}') AS {column}"))
            .collect();
        format!(
            "(SELECT {} FROM json_each({parameter})) AS j",
            extracted.join(", ")
        )
    }
}

/// `rows` in order, split so each part's JSON is at most `PUBLICATION_STATEMENT_BYTES`; a row larger than that goes alone.
fn byte_chunks(rows: Vec<Value>) -> Vec<Vec<Value>> {
    let mut chunks: Vec<Vec<Value>> = Vec::new();
    // The array's brackets, then each row and the comma or bracket after it.
    let mut bytes = 1;
    for row in rows {
        let size = row.to_string().len() + 1;
        if chunks.is_empty() || bytes + size > PUBLICATION_STATEMENT_BYTES {
            chunks.push(Vec::new());
            bytes = 1;
        }
        bytes += size;
        if let Some(chunk) = chunks.last_mut() {
            chunk.push(row);
        }
    }
    chunks
}

fn hex_text(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}
