//! A selection with the functions its nodes call, which every build of them plans.

use std::collections::BTreeSet;

use serde_json::Value;
use uuid::Uuid;

use crate::snapshots::constants::{FUNCTION_NODE_KINDS, GRAPH_KINDS};
use crate::snapshots::main::reads::decoded_snapshot_nodes::decoded_snapshot_nodes;
use crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::TransactionMode;

/// Add the allowed SQL functions called by selected nodes and their functions. On a cold cache release the planning read so the shared decoder can take a connection; retry plans revalidate under the writer.
pub(crate) async fn needed_functions(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    (selection, allowed): (&BTreeSet<String>, &BTreeSet<String>),
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, nodes) = if transaction.mode == TransactionMode::Read {
        if let Some(nodes) = decoded_snapshot_nodes(snapshot_id) {
            (transaction, nodes)
        } else {
            let store = transaction.store.clone();
            commit(transaction).await?;
            let nodes = snapshot_nodes(&store, snapshot_id).await?;
            (begin(&store, TransactionMode::Read).await?, nodes)
        }
    } else {
        let nodes = snapshot_nodes(&transaction.store, snapshot_id).await?;
        (transaction, nodes)
    };
    let in_graph = |key: &&str| GRAPH_KINDS.contains(&kind(key));
    let mut needed: BTreeSet<String> = selection.clone();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut pending: Vec<&str> = selection
        .iter()
        .map(String::as_str)
        .filter(in_graph)
        .collect();
    while let Some(key) = pending.pop() {
        if !seen.insert(key) {
            continue;
        }
        if let Some(deps) = nodes
            .get(key)
            .and_then(|node| node.definition.get("deps"))
            .and_then(Value::as_array)
        {
            for called in deps
                .iter()
                .filter_map(Value::as_str)
                .filter(|dep| FUNCTION_NODE_KINDS.contains(&kind(dep)))
            {
                if allowed.contains(called) {
                    needed.insert(called.to_owned());
                }
                pending.push(called);
            }
        }
    }
    Ok((transaction, needed))
}

/// The kind a node key names, before its colon.
fn kind(key: &str) -> &str {
    key.split_once(':').map_or("", |(kind, _)| kind)
}
