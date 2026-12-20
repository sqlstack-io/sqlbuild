//! Initial run and node rows written when a run is queued; the stored request records whether its own frozen inputs rewrite history.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use dagnet_core::digest::main::sha256_hex::sha256_hex;
use serde_json::{Value, json};

use crate::runs::_helpers::lifecycle::events::append_run_events;
use crate::runs::_helpers::requests::permissions::rewrites_history;
use crate::runs::constants::{AUDIT_KEY_PREFIX, QUEUED_EVENT_KINDS};
use crate::runs::models::RunRequest;
use crate::snapshots::main::reads::decoded_snapshot_nodes::decoded_snapshot_nodes;
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::snapshots::types::SnapshotNodes;
use chrono::DateTime;
use chrono::SecondsFormat;
use chrono::Utc;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;

/// The stored columns of a queued run's row, in the order `queued_row` holds them, with each one's PostgreSQL type.
const QUEUED_COLUMNS: [(&str, &str); 22] = [
    ("run_id", "UUID"),
    ("location_id", "UUID"),
    ("target", "TEXT"),
    ("snapshot_id", "UUID"),
    ("image_id", "TEXT"),
    ("kind", "TEXT"),
    ("origin", "TEXT"),
    ("job_key", "TEXT"),
    ("parent_run_id", "UUID"),
    ("root_run_id", "UUID"),
    ("trigger_id", "UUID"),
    ("tick_id", "UUID"),
    ("rerun_of_run_id", "UUID"),
    ("requested_by", "TEXT"),
    ("priority", "BIGINT"),
    ("selection_json", "JSONB"),
    ("write_set_digest", "TEXT"),
    ("queued_at", "TIMESTAMPTZ"),
    ("node_counts_json", "JSONB"),
    ("last_event_storage_id", "BIGINT"),
    ("request_json", "JSONB"),
    ("node_set_storage_id", "BIGINT"),
];

/// Each queued request's run row, at its queued event's storage `cursor`, and its pending nodes, in statements that do not grow with their number. A run already stored takes the new request and starts again.
async fn project_queued_runs(
    transaction: ControlTransaction,
    queued: &[(&RunRequest, i64)],
) -> Result<ControlTransaction, ControlError> {
    let postgres = transaction.is_postgres();
    let rows: Vec<Value> = queued
        .iter()
        .map(|(request, cursor)| queued_row(request, (*cursor, transaction.now)))
        .collect::<Result<_, _>>()?;
    let names: Vec<&str> = QUEUED_COLUMNS.iter().map(|(name, _)| *name).collect();
    let values: Vec<String> = QUEUED_COLUMNS
        .iter()
        .enumerate()
        .map(|(index, (_, kind))| {
            if postgres {
                format!("CAST(j.value->>{index} AS {kind})")
            } else {
                format!("json_extract(j.value, '$[{index}]')")
            }
        })
        .collect();
    let source = if postgres {
        "jsonb_array_elements(CAST($1 AS JSONB)) AS j(value)"
    } else {
        "json_each($1) AS j WHERE true"
    };
    let (transaction, _) = query(transaction, &format!(
        "INSERT INTO sqb_runs ({}, status) SELECT {}, 'queued' FROM {source} \
         ON CONFLICT (run_id) DO UPDATE SET location_id=excluded.location_id,target=excluded.target,snapshot_id=excluded.snapshot_id, \
         image_id=excluded.image_id,kind=excluded.kind,origin=excluded.origin,job_key=excluded.job_key,parent_run_id=excluded.parent_run_id, \
         root_run_id=excluded.root_run_id,trigger_id=excluded.trigger_id,tick_id=excluded.tick_id,rerun_of_run_id=excluded.rerun_of_run_id, \
         requested_by=excluded.requested_by,priority=excluded.priority,selection_json=excluded.selection_json,write_set_digest=excluded.write_set_digest, \
         status=excluded.status,queued_at=excluded.queued_at,node_counts_json=excluded.node_counts_json,last_event_storage_id=excluded.last_event_storage_id, \
         request_json=excluded.request_json,node_set_storage_id=excluded.node_set_storage_id,status_reason=NULL,launched_at=NULL,started_at=NULL,ended_at=NULL,cancel_requested_at=NULL",
        names.join(","), values.join(",")),
        vec![Parameter::Json(Value::Array(rows))]).await?;
    let pending: Vec<(&RunRequest, &BTreeSet<String>)> = queued
        .iter()
        .map(|(request, _)| (*request, &request.selection))
        .collect();
    insert_pending_nodes(transaction, &pending).await
}

/// `request`'s run row, queued at `now` at its queued event's storage `cursor`, holding `QUEUED_COLUMNS` in order as each store binds them: JSON as its text and a time as RFC 3339 text.
fn queued_row(
    request: &RunRequest,
    (cursor, now): (i64, DateTime<Utc>),
) -> Result<Value, ControlError> {
    let selection = serde_json::to_value(&request.selection)
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok(json!([
        request.run_id,
        request.location_id,
        request.target,
        request.snapshot_id,
        request.image_id,
        request.kind.as_str(),
        request.origin.as_str(),
        request.job_key,
        request.parent_run_id,
        request.root_run_id,
        request.trigger_id,
        request.tick_id,
        request.rerun_of_run_id,
        request.requested_by,
        request.priority,
        selection.to_string(),
        write_set_digest(request)?,
        now.to_rfc3339_opts(SecondsFormat::Micros, true),
        pending_counts(request).to_string(),
        cursor,
        stored_request(request).to_string(),
        cursor,
    ]))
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
        vec![Parameter::Id(request.run_id), Parameter::Json(stored_request(request)), Parameter::Json(selection),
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
        "UPDATE sqb_runs SET snapshot_id=$2, image_id=$3, request_json=$4, selection_json=$5, write_set_digest=$6, node_counts_json=$7 \
         WHERE run_id=$1 AND status='queued' AND worker_instance IS NULL RETURNING run_id",
        vec![Parameter::Id(request.run_id), Parameter::Id(request.snapshot_id), Parameter::OptionalText(request.image_id.clone()),
            Parameter::Json(stored_request(request)), Parameter::Json(selection), Parameter::Text(write_set_digest(request)?),
            Parameter::Json(pending_counts(request))]).await?;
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
    let source = if transaction.is_postgres() {
        "jsonb_to_recordset(CAST($1 AS JSONB)) AS j(run_id UUID, node_key TEXT, writes BOOLEAN, materialization TEXT)"
    } else {
        "(SELECT json_extract(value, '$.run_id') AS run_id, json_extract(value, '$.node_key') AS node_key, json_extract(value, '$.writes') AS writes, \
         json_extract(value, '$.materialization') AS materialization FROM json_each($1)) AS j"
    };
    let (transaction, _) = query(
        transaction,
        &format!(
            "INSERT INTO sqb_run_nodes (run_id, node_key, status, writes, materialization) \
             SELECT j.run_id, j.node_key, 'pending', j.writes, j.materialization FROM {source}"
        ),
        vec![Parameter::Json(Value::Array(rows))],
    )
    .await?;
    Ok(transaction)
}

/// Queue already frozen runs without expanding their membership again.
pub(crate) async fn queue_members(
    transaction: ControlTransaction,
    requests: Vec<&RunRequest>,
) -> Result<ControlTransaction, ControlError> {
    let mut events: Vec<((Uuid, Uuid), &str, Value)> = Vec::new();
    for request in &requests {
        for kind in QUEUED_EVENT_KINDS {
            let event_id = Uuid::new_v5(&request.run_id, kind.as_bytes());
            events.push((
                (request.run_id, event_id),
                kind,
                json!({"request": request}),
            ));
        }
    }
    let (transaction, cursors) = append_run_events(transaction, events).await?;
    let queued: Vec<(&RunRequest, i64)> = requests
        .into_iter()
        .zip(cursors.chunks(QUEUED_EVENT_KINDS.len()))
        .map(|(request, cursors)| {
            let cursor = cursors.last().ok_or_else(|| {
                ControlError::Invalid("queued event has no storage cursor".into())
            })?;
            Ok((request, *cursor))
        })
        .collect::<Result<_, ControlError>>()?;
    project_queued_runs(transaction, &queued).await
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
