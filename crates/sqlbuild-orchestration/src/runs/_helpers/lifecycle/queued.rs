//! Initial run and node rows written when a run is queued; `rewrite_history` records what the request's own frozen inputs rewrite.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sqlbuild_recall::records::main::sha256_hex::sha256_hex;

use crate::runs::_helpers::requests::permissions::rewrites_history;
use crate::runs::constants::AUDIT_KEY_PREFIX;
use crate::runs::models::RunRequest;
use crate::snapshots::main::reads::decoded_snapshot_nodes::decoded_snapshot_nodes;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

pub(crate) async fn project_queued_run(
    mut transaction: ControlTransaction,
    request: &RunRequest,
    cursor: i64,
) -> Result<ControlTransaction, ControlError> {
    let now = transaction.now;
    let selection = serde_json::to_value(&request.selection)
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let digest = write_set_digest(request)?;
    (transaction, _) = query(transaction,
        "INSERT INTO sqb_runs (run_id, location_id, target, snapshot_id, image_id, kind, origin, job_key, parent_run_id, root_run_id, trigger_id, tick_id, rerun_of_run_id, \
         requested_by, priority, selection_json, write_set_digest, status, queued_at, node_counts_json, last_event_storage_id, request_json, rewrite_history, node_set_storage_id) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,'queued',$18,$19,$20,$21,$22,$20) \
         ON CONFLICT (run_id) DO UPDATE SET location_id=excluded.location_id,target=excluded.target,snapshot_id=excluded.snapshot_id, \
         image_id=excluded.image_id,kind=excluded.kind,origin=excluded.origin,job_key=excluded.job_key,parent_run_id=excluded.parent_run_id, \
         root_run_id=excluded.root_run_id,trigger_id=excluded.trigger_id,tick_id=excluded.tick_id,rerun_of_run_id=excluded.rerun_of_run_id, \
         requested_by=excluded.requested_by,priority=excluded.priority,selection_json=excluded.selection_json,write_set_digest=excluded.write_set_digest, \
         status=excluded.status,queued_at=excluded.queued_at,node_counts_json=excluded.node_counts_json,last_event_storage_id=excluded.last_event_storage_id, \
         request_json=excluded.request_json,rewrite_history=excluded.rewrite_history,node_set_storage_id=excluded.node_set_storage_id,status_reason=NULL,launched_at=NULL,started_at=NULL,ended_at=NULL,cancel_requested_at=NULL",
        vec![Parameter::Id(request.run_id), Parameter::Id(request.location_id), Parameter::Text(request.target.clone()), Parameter::Id(request.snapshot_id),
            Parameter::OptionalText(request.image_id.clone()), Parameter::Text(request.kind.as_str().into()), Parameter::Text(request.origin.as_str().into()),
            Parameter::OptionalText(request.job_key.clone()), Parameter::OptionalId(request.parent_run_id), Parameter::Id(request.root_run_id),
            Parameter::OptionalId(request.trigger_id), Parameter::OptionalId(request.tick_id), Parameter::OptionalId(request.rerun_of_run_id),
            Parameter::Text(request.requested_by.clone()), Parameter::Integer(request.priority), Parameter::Json(selection), Parameter::Text(digest),
            Parameter::Time(now), Parameter::Json(pending_counts(request)), Parameter::Integer(cursor), Parameter::Json(json!(request)),
            Parameter::Boolean(rewrites_history(request, std::slice::from_ref(request)))]).await?;
    insert_pending_nodes(transaction, request, &request.selection).await
}

/// A queued run no worker has claimed now also selects `added`: its row takes the new request and each added node starts pending. Whether it was still unclaimed.
pub(crate) async fn extend_queued_run(
    transaction: ControlTransaction,
    request: &RunRequest,
    added: &BTreeSet<String>,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, unclaimed) = rewrite_queued_request(transaction, request).await?;
    if !unclaimed {
        return Ok((transaction, false));
    }
    Ok((
        insert_pending_nodes(transaction, request, added).await?,
        true,
    ))
}

/// A queued run no worker has claimed no longer selects `removed`: its row takes the new request and their pending nodes go. Whether it was still unclaimed.
pub(crate) async fn narrow_queued_run(
    transaction: ControlTransaction,
    request: &RunRequest,
    removed: &BTreeSet<String>,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (mut transaction, unclaimed) = rewrite_queued_request(transaction, request).await?;
    if !unclaimed {
        return Ok((transaction, false));
    }
    for node in removed {
        (transaction, _) = query(
            transaction,
            "DELETE FROM sqb_run_nodes WHERE run_id=$1 AND node_key=$2 AND status='pending'",
            vec![Parameter::Id(request.run_id), Parameter::Text(node.clone())],
        )
        .await?;
    }
    Ok((transaction, true))
}

/// The queued run's row takes its changed request, selection and write set, unless a worker has claimed it and so already holds its request. Whether it did.
async fn rewrite_queued_request(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    let selection = serde_json::to_value(&request.selection)
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, rows) = query(transaction,
        "UPDATE sqb_runs SET request_json=$2, selection_json=$3, write_set_digest=$4, node_counts_json=$5 \
         WHERE run_id=$1 AND status='queued' AND worker_instance IS NULL RETURNING run_id",
        vec![Parameter::Id(request.run_id), Parameter::Json(json!(request)), Parameter::Json(selection),
            Parameter::Text(write_set_digest(request)?), Parameter::Json(pending_counts(request))]).await?;
    Ok((transaction, !rows.is_empty()))
}

/// A queued member no worker has claimed now runs `request`, on another snapshot: its row takes the request, snapshot and image, and its pending nodes are projected again from that snapshot. Whether it was still unclaimed.
pub(crate) async fn refreeze_queued_run(
    transaction: ControlTransaction,
    request: &RunRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    let selection = serde_json::to_value(&request.selection)
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, rows) = query(transaction,
        "UPDATE sqb_runs SET snapshot_id=$2, image_id=$3, request_json=$4, selection_json=$5, write_set_digest=$6, node_counts_json=$7, rewrite_history=$8 \
         WHERE run_id=$1 AND status='queued' AND worker_instance IS NULL RETURNING run_id",
        vec![Parameter::Id(request.run_id), Parameter::Id(request.snapshot_id), Parameter::OptionalText(request.image_id.clone()),
            Parameter::Json(json!(request)), Parameter::Json(selection), Parameter::Text(write_set_digest(request)?),
            Parameter::Json(pending_counts(request)),
            Parameter::Boolean(rewrites_history(request, std::slice::from_ref(request)))]).await?;
    if rows.is_empty() {
        return Ok((transaction, false));
    }
    let (transaction, _) = query(
        transaction,
        "DELETE FROM sqb_run_nodes WHERE run_id=$1",
        vec![Parameter::Id(request.run_id)],
    )
    .await?;
    Ok((
        insert_pending_nodes(transaction, request, &request.selection).await?,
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
            Parameter::Json(json!(request)),
        ],
    )
    .await?;
    Ok(transaction)
}

/// A queued run's node counts: every selected node pending, not counting audits, which get their rows as they run.
fn pending_counts(request: &RunRequest) -> Value {
    let nodes = request.selection.iter();
    json!({"pending": nodes.filter(|key| !key.starts_with(AUDIT_KEY_PREFIX)).count()})
}

fn write_set_digest(request: &RunRequest) -> Result<String, ControlError> {
    Ok(sha256_hex(
        &serde_json::to_vec(&request.write_set)
            .map_err(|error| ControlError::Invalid(error.to_string()))?,
    ))
}

/// Each of `nodes` but audits starts pending, with whether the run writes it and its materialization, in statements that do not grow with their number. A selected audit gets its row from its check facts once it runs, as an audit that runs with its node does. Materializations come from the snapshot's shared decode when another reader has made it, otherwise from decoding these nodes alone.
async fn insert_pending_nodes(
    transaction: ControlTransaction,
    request: &RunRequest,
    nodes: &BTreeSet<String>,
) -> Result<ControlTransaction, ControlError> {
    let nodes: &BTreeSet<String> = &nodes
        .iter()
        .filter(|key| !key.starts_with(AUDIT_KEY_PREFIX))
        .cloned()
        .collect();
    if nodes.is_empty() {
        return Ok(transaction);
    }
    let shared = decoded_snapshot_nodes(request.snapshot_id);
    let (transaction, read) = match shared {
        Some(_) => (transaction, BTreeMap::new()),
        None => read_snapshot_nodes(transaction, request.snapshot_id, nodes).await?,
    };
    let definitions = shared.as_deref().unwrap_or(&read);
    let rows: Vec<Value> = nodes
        .iter()
        .map(|node| {
            let materialization = definitions
                .get(node)
                .and_then(|definition| definition.definition.get("materialization"))
                .and_then(Value::as_str);
            json!({"node_key": node, "writes": request.write_set.contains(node), "materialization": materialization})
        })
        .collect();
    let source = if transaction.is_postgres() {
        "jsonb_to_recordset(CAST($2 AS JSONB)) AS j(node_key TEXT, writes BOOLEAN, materialization TEXT)"
    } else {
        "(SELECT json_extract(value, '$.node_key') AS node_key, json_extract(value, '$.writes') AS writes, \
         json_extract(value, '$.materialization') AS materialization FROM json_each($2)) AS j"
    };
    let (transaction, _) = query(
        transaction,
        &format!(
            "INSERT INTO sqb_run_nodes (run_id, node_key, status, writes, materialization) \
             SELECT $1, j.node_key, 'pending', j.writes, j.materialization FROM {source}"
        ),
        vec![
            Parameter::Id(request.run_id),
            Parameter::Json(Value::Array(rows)),
        ],
    )
    .await?;
    Ok(transaction)
}
