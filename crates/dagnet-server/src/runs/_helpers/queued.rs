use crate::runs::models::QueuedRun;
use chrono::{DateTime, SecondsFormat, Utc};
use dagnet_core::digest::main::sha256_hex::sha256_hex;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::Value;
use serde_json::json;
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

/// Each queued request's run row, at its queued event's storage `cursor`, in statements that do not grow with their number. A run already stored takes the new request and starts again.
pub(crate) async fn project_queued_runs<R>(
    transaction: ControlTransaction,
    queued: &[(&R, i64)],
    project: impl Fn(&R) -> QueuedRun<'_>,
) -> Result<ControlTransaction, ControlError> {
    let postgres = transaction.is_postgres();
    let rows: Vec<Value> = queued
        .iter()
        .map(|(request, cursor)| queued_row(&project(request), (*cursor, transaction.now)))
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
        "INSERT INTO {{prefix}}runs ({}, status) SELECT {}, 'queued' FROM {source} \
         ON CONFLICT (run_id) DO UPDATE SET location_id=excluded.location_id,target=excluded.target,snapshot_id=excluded.snapshot_id, \
         image_id=excluded.image_id,kind=excluded.kind,origin=excluded.origin,job_key=excluded.job_key,parent_run_id=excluded.parent_run_id, \
         root_run_id=excluded.root_run_id,trigger_id=excluded.trigger_id,tick_id=excluded.tick_id,rerun_of_run_id=excluded.rerun_of_run_id, \
         requested_by=excluded.requested_by,priority=excluded.priority,selection_json=excluded.selection_json,write_set_digest=excluded.write_set_digest, \
         status=excluded.status,queued_at=excluded.queued_at,node_counts_json=excluded.node_counts_json,last_event_storage_id=excluded.last_event_storage_id, \
         request_json=excluded.request_json,node_set_storage_id=excluded.node_set_storage_id,status_reason=NULL,launched_at=NULL,started_at=NULL,ended_at=NULL,cancel_requested_at=NULL",
        names.join(","), values.join(",")),
        vec![Parameter::Json(Value::Array(rows))]).await?;
    Ok(transaction)
}

/// `request`'s run row, queued at `now` at its queued event's storage `cursor`, holding `QUEUED_COLUMNS` in order as each store binds them: JSON as its text and a time as RFC 3339 text.
fn queued_row(
    request: &QueuedRun<'_>,
    (cursor, now): (i64, DateTime<Utc>),
) -> Result<Value, ControlError> {
    let selection = serde_json::to_value(request.selection)
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    Ok(json!([
        request.admission.run_id,
        request.admission.location_id,
        request.admission.target,
        request.admission.snapshot_id,
        request.image_id,
        request.kind,
        request.origin,
        request.job_key,
        request.admission.parent_run_id,
        request.root_run_id,
        request.trigger_id,
        request.tick_id,
        request.rerun_of_run_id,
        request.requested_by,
        request.admission.priority,
        selection.to_string(),
        write_set_digest(request)?,
        now.to_rfc3339_opts(SecondsFormat::Micros, true),
        json!({"pending":request.pending}).to_string(),
        cursor,
        request.stored.to_string(),
        cursor,
    ]))
}

pub(crate) fn write_set_digest(request: &QueuedRun<'_>) -> Result<String, ControlError> {
    Ok(sha256_hex(
        &serde_json::to_vec(request.admission.write_set)
            .map_err(|error| ControlError::Invalid(error.to_string()))?,
    ))
}
