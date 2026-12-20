//! Resolve many jobs' physical writers from one pinned snapshot together.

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

/// Each job's write set, as `job_write_set` resolves one, in order: its selected writers, the managed sources it loads, and loader chains of sources its selected models read. Every job's nodes are read together, so the reads do not grow with the number of jobs.
pub(crate) async fn job_write_sets(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
    jobs: &[(&BTreeSet<String>, &BTreeMap<String, Value>)],
) -> Result<(ControlTransaction, Vec<BTreeSet<String>>), ControlError> {
    let selections: BTreeSet<String> = jobs
        .iter()
        .flat_map(|(selection, _)| selection.iter().cloned())
        .collect();
    let (transaction, selected) = listed_writers(transaction, snapshot_id, &selections).await?;
    let mut resolved: Vec<(BTreeSet<String>, BTreeSet<String>, BTreeSet<String>)> =
        Vec::with_capacity(jobs.len());
    for (selection, settings) in jobs {
        let listed = selection
            .iter()
            .filter_map(|key| selected.get_key_value(key));
        resolved.push(selected_writers(listed, loads_model_sources(settings)));
    }
    let candidates: BTreeSet<String> = resolved
        .iter()
        .flat_map(|(_, candidates, _)| candidates.iter().cloned())
        .collect();
    let (transaction, sources) = listed_writers(transaction, snapshot_id, &candidates).await?;
    let mut written: Vec<BTreeSet<String>> = Vec::with_capacity(resolved.len());
    for (mut writers, candidates, model_reads) in resolved {
        let listed = candidates
            .iter()
            .filter_map(|key| sources.get_key_value(key));
        writers.extend(managed_sources(listed, &model_reads));
        written.push(writers);
    }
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
