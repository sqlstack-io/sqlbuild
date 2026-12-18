//! Resolve a job's physical writers from its pinned snapshot.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use uuid::Uuid;

use crate::snapshots::_helpers::write_set::{
    loads_model_sources, managed_sources, selected_writers,
};
use crate::snapshots::main::reads::decoded_snapshot_nodes::decoded_snapshot_nodes;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::main::write_sets::writer_nodes::writer_nodes;
use crate::snapshots::models::WriterNode;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// Selected writers, the managed sources a build loads, and loader chains of sources selected models read; a selected source runs only its own loader.
pub(crate) async fn job_write_set(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    (selection, settings): (&BTreeSet<String>, &BTreeMap<String, Value>),
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, selected) = listed_writers(transaction, snapshot_id, selection).await?;
    let (mut written, candidates, model_reads) =
        selected_writers(&selected, loads_model_sources(settings));
    let (transaction, sources) = listed_writers(transaction, snapshot_id, &candidates).await?;
    written.extend(managed_sources(&sources, &model_reads));
    Ok((transaction, written))
}

/// The listed nodes' write-set facts: from the snapshot's shared decode when another reader has made it, so a large selection decodes nothing again; otherwise decoded for these keys alone, so a caller holding the writer lock never waits on a whole snapshot.
async fn listed_writers(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    keys: &BTreeSet<String>,
) -> Result<(ControlTransaction, BTreeMap<String, WriterNode>), ControlError> {
    if let Some(nodes) = decoded_snapshot_nodes(snapshot_id) {
        let listed = keys.iter().filter_map(|key| nodes.get_key_value(key));
        return Ok((transaction, writer_nodes(listed)));
    }
    let (transaction, nodes) = read_snapshot_nodes(transaction, snapshot_id, keys).await?;
    Ok((transaction, writer_nodes(&nodes)))
}
