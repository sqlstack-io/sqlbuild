//! Immutable body inserts shared by snapshot publication: each table's rows go in a few statements of bounded size, however many nodes there are.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use uuid::Uuid;

use crate::snapshots::_helpers::code_changes::previous_code_changes;
use crate::snapshots::constants::{CODE_CHANGED_KIND, MODULE_KEY_PREFIX};
use crate::snapshots::models::{PreparedNode, SnapshotInput};
use crate::store::errors::ControlError;
use crate::store::main::insert_bodies::insert_bodies;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};
use crate::store::types::Row;

/// Store `nodes` for `snapshot_id`. A node whose hash the current snapshot `previous` already has keeps its stored definition and source texts, since its hash covers them, so their bodies aren't sent again.
pub(crate) async fn store_nodes(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    nodes: BTreeMap<String, PreparedNode>,
    previous: &BTreeMap<String, String>,
) -> Result<ControlTransaction, ControlError> {
    let stored: BTreeSet<&String> = previous.values().collect();
    let mut definitions: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut texts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut node_rows: Vec<Value> = Vec::with_capacity(nodes.len());
    let mut source_rows: Vec<Value> = Vec::new();
    for (key, node) in nodes {
        let unstored = !stored.contains(&node.hash);
        for (kind, (hash, body)) in node.sources {
            source_rows.push(json!({"node_key": key, "kind": kind, "text_hash": hash}));
            if unstored {
                texts.entry(hash).or_insert(body);
            }
        }
        node_rows.push(json!({"node_key": key, "node_kind": node.kind, "node_hash": node.hash}));
        if unstored {
            definitions.entry(node.hash).or_insert(node.definition);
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

/// One row per changed node, `code_changed` when only its code changed, then one per module whose code changed.
pub(crate) async fn store_changes(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    (current, input): (Option<&Row>, &SnapshotInput),
    (previous, hashes): (&BTreeMap<String, String>, &BTreeMap<String, String>),
) -> Result<ControlTransaction, ControlError> {
    let (transaction, code) =
        previous_code_changes(transaction, current, input, (previous, hashes)).await?;
    let keys: BTreeSet<&String> = previous.keys().chain(hashes.keys()).collect();
    let nodes = keys.into_iter().filter_map(|key| {
        let (before, after) = (previous.get(key), hashes.get(key));
        let change_kind = match (before, after) {
            _ if before == after => return None,
            (None, _) => "added",
            (_, None) => "removed",
            _ if code.nodes.contains(key) => CODE_CHANGED_KIND,
            _ => "changed",
        };
        Some((key.clone(), change_kind, before, after))
    });
    let modules = code.modules.iter().map(|(path, (before, after))| {
        let change_kind = match (before, after) {
            (None, _) => "added",
            (_, None) => "removed",
            _ => "changed",
        };
        (
            format!("{MODULE_KEY_PREFIX}{path}"),
            change_kind,
            before.as_ref(),
            after.as_ref(),
        )
    });
    let rows: Vec<Value> = nodes
        .chain(modules)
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
    let source = transaction.json_rows("$2", columns);
    let names: Vec<&str> = columns.iter().map(|(column, _)| *column).collect();
    let selected: Vec<String> = names.iter().map(|column| format!("j.{column}")).collect();
    let statement = format!(
        "INSERT INTO {table} (snapshot_id, {}) SELECT $1, {} FROM {source}",
        names.join(", "),
        selected.join(", ")
    );
    let mut transaction = transaction;
    for chunk in ControlTransaction::json_chunks(rows) {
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
