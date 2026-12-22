//! Initial run and node rows written when a run is queued; the stored request records whether its own frozen inputs rewrite history.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use dagnet_server::runs::models::QueuedRun;
use dagnet_server::runs::types::AdmissionRequest;
use serde_json::{Value, json};

use crate::runs::_helpers::lifecycle::events::append_run_events;
use crate::runs::_helpers::requests::permissions::rewrites_history;
use crate::runs::constants::AUDIT_KEY_PREFIX;
use crate::runs::models::RunRequest;
use crate::snapshots::main::reads::decoded_snapshot_nodes::decoded_snapshot_nodes;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::types::SnapshotNodes;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;

fn project(request: &RunRequest) -> QueuedRun<'_> {
    QueuedRun {
        admission: request.admission(),
        image_id: request.image_id.as_deref(),
        kind: request.kind.as_str(),
        origin: request.origin.as_str(),
        job_key: request.job_key.as_deref(),
        root_run_id: request.root_run_id,
        trigger_id: request.trigger_id,
        tick_id: request.tick_id,
        rerun_of_run_id: request.rerun_of_run_id,
        requested_by: &request.requested_by,
        selection: &request.selection,
        pending: request
            .selection
            .iter()
            .filter(|key| !key.starts_with(AUDIT_KEY_PREFIX))
            .count(),
        stored: stored_request(request),
    }
}
/// A queued run no worker has claimed now also selects `added`: its row takes the new request and each added node starts pending. Whether it was still unclaimed.
pub(crate) async fn extend_queued_run(
    transaction: ControlTransaction,
    request: &RunRequest,
    added: &BTreeSet<String>,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, unclaimed) =
        dagnet_server::runs::main::queue::rewrite_queued_request::rewrite_queued_request(
            transaction,
            project(request),
        )
        .await?;
    if !unclaimed {
        return Ok((transaction, false));
    }
    Ok((
        insert_pending_nodes(transaction, &[(request, added)]).await?,
        true,
    ))
}

/// A queued run no worker has claimed no longer selects `removed`: its row takes the new request and their pending nodes go. Whether it was still unclaimed.
pub(crate) async fn narrow_queued_run(
    transaction: ControlTransaction,
    request: &RunRequest,
    removed: &BTreeSet<String>,
) -> Result<(ControlTransaction, bool), ControlError> {
    dagnet_server::runs::main::queue::narrow_queued_run::narrow_queued_run(
        transaction,
        project(request),
        removed,
    )
    .await
}
/// A queued member no worker has claimed now runs `request`, on another snapshot: its row takes the request, snapshot and image, and its pending nodes are projected again from that snapshot. Whether it was still unclaimed.
pub(crate) async fn refreeze_queued_run(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, unclaimed) =
        dagnet_server::runs::main::queue::refreeze_queued_run::refreeze_queued_run(
            transaction,
            project(request),
        )
        .await?;
    if !unclaimed {
        return Ok((transaction, false));
    }
    Ok((
        insert_pending_nodes(transaction, &[(request, &request.selection)]).await?,
        true,
    ))
}

/// A claimed run's frozen request takes the stale inputs found as it starts.
pub(crate) async fn record_stale_reads(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET request_json=$2 WHERE run_id=$1",
        vec![
            Parameter::Id(request.run_id),
            Parameter::Json(stored_request(request)),
        ],
    )
    .await?;
    Ok(transaction)
}

/// Each run's listed nodes but audits start pending, with whether the run writes each and its materialization, in statements that do not grow with their number. A selected audit gets its row from its check facts once it runs, as an audit that runs with its node does. Materializations come from each snapshot's shared decode when another reader has made it, otherwise from decoding the listed nodes alone, once per snapshot.
async fn insert_pending_nodes(
    mut transaction: ControlTransaction,
    runs: &[(&RunRequest, &BTreeSet<String>)],
) -> Result<ControlTransaction, ControlError> {
    let mut listed: BTreeMap<Uuid, BTreeSet<String>> = BTreeMap::new();
    for (request, nodes) in runs {
        let nodes = nodes
            .iter()
            .filter(|key| !key.starts_with(AUDIT_KEY_PREFIX));
        listed
            .entry(request.snapshot_id)
            .or_default()
            .extend(nodes.cloned());
    }
    listed.retain(|_, nodes| !nodes.is_empty());
    if listed.is_empty() {
        return Ok(transaction);
    }
    let mut definitions: BTreeMap<Uuid, SnapshotNodes> = BTreeMap::new();
    for (snapshot_id, nodes) in &listed {
        let decoded = match decoded_snapshot_nodes(*snapshot_id) {
            Some(shared) => shared,
            None => {
                let read;
                (transaction, read) = read_snapshot_nodes(transaction, *snapshot_id, nodes).await?;
                Arc::new(read)
            }
        };
        definitions.insert(*snapshot_id, decoded);
    }
    let mut rows: Vec<Value> = Vec::new();
    for (request, nodes) in runs {
        let decoded = definitions.get(&request.snapshot_id);
        for node in nodes
            .iter()
            .filter(|key| !key.starts_with(AUDIT_KEY_PREFIX))
        {
            let materialization = decoded
                .and_then(|decoded| decoded.get(node))
                .and_then(|definition| definition.definition.get("materialization"))
                .and_then(Value::as_str);
            rows.push(json!({"run_id": request.run_id, "node_key": node, "writes": request.write_set.contains(node), "materialization": materialization}));
        }
    }
    dagnet_server::runs::main::queue::insert_pending_nodes::insert_pending_nodes(transaction, rows)
        .await
}
/// Queue already frozen runs without expanding their membership again.
pub(crate) async fn queue_members(
    transaction: ControlTransaction,
    requests: Vec<&RunRequest>,
) -> Result<ControlTransaction, ControlError> {
    let transaction = dagnet_server::runs::main::queue::queue_members::queue_members(
        transaction,
        &requests,
        project,
        append_run_events,
    )
    .await?;
    let pending: Vec<_> = requests
        .into_iter()
        .map(|request| (request, &request.selection))
        .collect();
    insert_pending_nodes(transaction, &pending).await
}
/// `request` as its run row stores it: the request, and `rewrite_history` when its own frozen inputs rewrite history.
pub(in crate::runs) fn stored_request(request: &RunRequest) -> Value {
    let mut stored: Value = json!(request);
    if rewrites_history(request, std::slice::from_ref(request))
        && let Value::Object(fields) = &mut stored
    {
        fields.insert("rewrite_history".to_owned(), Value::Bool(true));
    }
    stored
}
