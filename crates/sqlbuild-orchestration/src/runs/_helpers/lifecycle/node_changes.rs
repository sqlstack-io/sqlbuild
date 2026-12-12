//! A worker's consecutive node changes to one run publish in a fixed number of statements, as `change_run_in` publishes each in turn, so a writer turn's cost doesn't grow with its changes.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::run_output::constants::NODE_LOG_MESSAGE_BYTES;
use crate::runs::_helpers::lifecycle::changes::{
    validate_authority, validate_change, validate_retry,
};
use crate::runs::_helpers::lifecycle::events::append_run_progresses;
use crate::runs::_helpers::lifecycle::publish_change::change_payload;
use crate::runs::constants::{NODE_PENDING, NODE_RUNNING};
use crate::runs::models::{
    ChangingRun, NodeAction, NodeOutcome, RunAuthority, RunChange, RunChangeRequest,
};
use crate::store::errors::ControlError;
use crate::store::main::decode_row::decode_row;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};
use crate::store::types::Row;

/// The node row columns a start or finish writes, with their PostgreSQL types; a null `started_at`, `finished_storage_id` or `rows_so_far` keeps the stored value.
const TRANSITION_COLUMNS: [(&str, &str); 14] = [
    ("node_key", "TEXT"),
    ("status", "TEXT"),
    ("started_at", "TIMESTAMPTZ"),
    ("ended_at", "TIMESTAMPTZ"),
    ("rows_affected", "BIGINT"),
    ("table_rows", "BIGINT"),
    ("no_change_reason", "TEXT"),
    ("error_code", "TEXT"),
    ("skipped_because_of", "TEXT"),
    ("action", "TEXT"),
    ("warning_count", "BIGINT"),
    ("changed_storage_id", "BIGINT"),
    ("finished_storage_id", "BIGINT"),
    ("rows_so_far", "BIGINT"),
];

/// The node row columns a progress report writes to a running node no start or finish in the same changes touches.
const PROGRESS_COLUMNS: [(&str, &str); 3] = [
    ("node_key", "TEXT"),
    ("rows_so_far", "BIGINT"),
    ("changed_storage_id", "BIGINT"),
];

/// The node log columns a `ctx.log` line writes.
const LOG_COLUMNS: [(&str, &str); 5] = [
    ("event_id", "UUID"),
    ("node_key", "TEXT"),
    ("level", "TEXT"),
    ("message", "TEXT"),
    ("logged_at", "TIMESTAMPTZ"),
];

/// Whether `change_run_in` publishes `request` from `authority` with nothing beyond its event, its node's row and the run's counts, so it can publish with its neighbours: a worker's node start, progress, log line or finish, but not a failed finish, which queues the node's retry.
pub(crate) fn batched_node_change(authority: RunAuthority<'_>, request: &RunChangeRequest) -> bool {
    matches!(authority, RunAuthority::Worker { .. })
        && match &request.change {
            RunChange::NodeStarted { .. }
            | RunChange::NodeProgress { .. }
            | RunChange::NodeLog { .. } => true,
            RunChange::NodeFinished { outcome, .. } => *outcome != NodeOutcome::Failed,
            _ => false,
        }
}

/// What one node's row becomes after the changes, and which of them wrote it last.
struct NodeRow {
    status: String,
    transition: Option<Value>,
    rows_so_far: Option<i64>,
    changed: usize,
}

/// Publish `requests`, all to run `run_id` and each a `batched_node_change`, at `times`, one each and strictly increasing, as `change_run_in` publishes them one by one: each answer says whether its change was new, and any change `change_run_in` refuses fails them all with its error.
pub(crate) async fn publish_node_changes(
    transaction: ControlTransaction,
    (authority, run_id): (RunAuthority<'_>, Uuid),
    (requests, times): (&[RunChangeRequest], &[DateTime<Utc>]),
) -> Result<(ControlTransaction, Vec<bool>), ControlError> {
    for request in requests {
        validate_authority(authority, request)?;
    }
    let (transaction, stored) = stored_events(transaction, requests).await?;
    let mut fresh: HashMap<Uuid, &RunChangeRequest> = HashMap::new();
    let mut applied: Vec<bool> = Vec::with_capacity(requests.len());
    for request in requests {
        let body = json!({"change": request});
        if let Some(previous) = stored.get(&request.event_id.to_string()) {
            validate_retry(previous, request, &body)?;
            applied.push(false);
        } else if let Some(earlier) = fresh.get(&request.event_id) {
            if earlier.change != request.change || earlier.run_id != request.run_id {
                return Err(ControlError::Invalid(
                    "run change event ID already has different content".into(),
                ));
            }
            applied.push(false);
        } else {
            fresh.insert(request.event_id, request);
            applied.push(true);
        }
    }
    let new: Vec<(usize, &RunChangeRequest)> = requests
        .iter()
        .enumerate()
        .filter(|(index, _)| applied[*index])
        .collect();
    if new.is_empty() {
        return Ok((transaction, applied));
    }
    let (transaction, rows) = query(
        transaction,
        "SELECT r.status, r.cancel_requested_at, r.node_counts_json, r.worker_instance FROM sqb_runs r WHERE r.run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let state: ChangingRun = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("run does not exist".into()))?,
    )?;
    let keys: Vec<&str> = new
        .iter()
        .filter_map(|(_, request)| match &request.change {
            RunChange::NodeLog { .. } => None,
            change => change.node_key(),
        })
        .collect();
    let (transaction, mut nodes) = node_statuses(transaction, run_id, &keys).await?;
    let mut counts: BTreeMap<String, i64> = state.node_counts_json.clone();
    let mut logs: Vec<(usize, Value)> = Vec::new();
    for (position, (index, request)) in new.iter().enumerate() {
        validate_change(&state, request)?;
        let now = times[*index];
        match &request.change {
            RunChange::NodeLog {
                node_key,
                level,
                message,
            } => {
                if message.len() > NODE_LOG_MESSAGE_BYTES {
                    return Err(ControlError::Invalid(
                        "a ctx.log message is longer than its limit".into(),
                    ));
                }
                logs.push((
                    position,
                    json!({"event_id": request.event_id, "node_key": node_key, "level": level.as_str(), "message": message, "logged_at": stamp(now)}),
                ));
            }
            RunChange::NodeProgress {
                node_key,
                rows_so_far,
            } => {
                if let Some(node) = nodes.get_mut(node_key.as_str())
                    && node.status == NODE_RUNNING
                {
                    node.rows_so_far = Some(*rows_so_far);
                    node.changed = position;
                }
            }
            change => {
                let (node_key, transition) = transition(change, now)?;
                let node = nodes.get_mut(node_key).ok_or_else(|| {
                    ControlError::Invalid("node is not one of the run's nodes".into())
                })?;
                let status = transition["status"].as_str().unwrap_or_default().to_owned();
                if node.status != NODE_PENDING
                    && (node.status != NODE_RUNNING || status == NODE_RUNNING)
                {
                    return Err(ControlError::Invalid(
                        "node change is inconsistent with its current outcome".into(),
                    ));
                }
                moved(&mut counts, (&node.status, &status))?;
                let started_at = match (&node.transition, status == NODE_RUNNING) {
                    (_, true) => json!(stamp(now)),
                    (Some(earlier), false) => earlier["started_at"].clone(),
                    (None, false) => Value::Null,
                };
                let mut transition = transition;
                transition["started_at"] = started_at;
                node.status = status;
                node.transition = Some(transition);
                node.changed = position;
            }
        }
    }
    let events: Vec<(Uuid, &str, Value, DateTime<Utc>)> = new
        .iter()
        .map(|(index, request)| {
            (
                request.event_id,
                request.change.event_type(),
                change_payload(request),
                times[*index],
            )
        })
        .collect();
    let (transaction, cursors) = append_run_progresses(transaction, run_id, events).await?;
    let mut transitions: Vec<Value> = Vec::new();
    let mut progress: Vec<Value> = Vec::new();
    for (node_key, node) in nodes {
        let changed = cursors[node.changed];
        match node.transition {
            Some(mut row) => {
                row["node_key"] = json!(node_key);
                row["changed_storage_id"] = json!(changed);
                if row["finished_storage_id"].as_bool() == Some(true) {
                    row["finished_storage_id"] = json!(changed);
                } else {
                    row["finished_storage_id"] = Value::Null;
                }
                row["rows_so_far"] = json!(node.rows_so_far);
                transitions.push(row);
            }
            None => {
                if let Some(rows_so_far) = node.rows_so_far {
                    progress.push(json!({"node_key": node_key, "rows_so_far": rows_so_far, "changed_storage_id": changed}));
                }
            }
        }
    }
    let mut transaction = transaction;
    if !transitions.is_empty() {
        let (with, source) = recordset(&transaction, &TRANSITION_COLUMNS, "$1");
        (transaction, _) = query(transaction, &format!(
            "{with}UPDATE sqb_run_nodes AS n SET status=j.status, started_at=COALESCE(j.started_at, n.started_at), ended_at=j.ended_at, \
             rows_affected=j.rows_affected, error_code=j.error_code, skipped_because_of=j.skipped_because_of, table_rows=j.table_rows, \
             no_change_reason=j.no_change_reason, action=j.action, changed_storage_id=j.changed_storage_id, warning_count=j.warning_count, \
             finished_storage_id=COALESCE(j.finished_storage_id, n.finished_storage_id), rows_so_far=COALESCE(j.rows_so_far, n.rows_so_far) \
             FROM {source} WHERE n.run_id=$2 AND n.kind='node' AND n.node_key=j.node_key"),
            vec![Parameter::Json(Value::Array(transitions)), Parameter::Id(run_id)]).await?;
    }
    if !progress.is_empty() {
        let (with, source) = recordset(&transaction, &PROGRESS_COLUMNS, "$1");
        (transaction, _) = query(transaction, &format!(
            "{with}UPDATE sqb_run_nodes AS n SET rows_so_far=j.rows_so_far, changed_storage_id=j.changed_storage_id \
             FROM {source} WHERE n.run_id=$2 AND n.kind='node' AND n.node_key=j.node_key AND n.status='{NODE_RUNNING}'"),
            vec![Parameter::Json(Value::Array(progress)), Parameter::Id(run_id)]).await?;
    }
    if !logs.is_empty() {
        let (with, source) = recordset(&transaction, &LOG_COLUMNS, "$1");
        let rows: Vec<Value> = logs.into_iter().map(|(_, row)| row).collect();
        (transaction, _) = query(transaction, &format!(
            "{with}INSERT INTO sqb_run_node_logs (run_id, event_id, node_key, level, message, logged_at) \
             SELECT $2, j.event_id, j.node_key, j.level, j.message, j.logged_at FROM {source} WHERE true \
             ON CONFLICT (run_id, event_id) DO NOTHING"),
            vec![Parameter::Json(Value::Array(rows)), Parameter::Id(run_id)]).await?;
    }
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET node_counts_json=$1, last_event_storage_id=$2 WHERE run_id=$3",
        vec![
            Parameter::Json(json!(counts)),
            Parameter::Integer(cursors.iter().copied().max().unwrap_or_default()),
            Parameter::Id(run_id),
        ],
    )
    .await?;
    Ok((transaction, applied))
}

/// The events of `requests` the store already holds, by event ID, in one statement.
async fn stored_events(
    transaction: ControlTransaction,
    requests: &[RunChangeRequest],
) -> Result<(ControlTransaction, HashMap<String, Row>), ControlError> {
    let ids: Vec<String> = requests
        .iter()
        .map(|request| request.event_id.to_string())
        .collect();
    let listed = listed(&transaction);
    let (transaction, rows) = query(
        transaction,
        &format!("SELECT event_id, invocation_id, payload FROM recall_events WHERE event_id IN ({listed})"),
        vec![Parameter::Json(json!(ids))],
    )
    .await?;
    let mut stored = HashMap::with_capacity(rows.len());
    for row in rows {
        let Some(event_id) = row
            .get("event_id")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            continue;
        };
        stored.entry(event_id).or_insert(row);
    }
    Ok((transaction, stored))
}

/// The stored status of each of run `run_id`'s nodes in `keys`, in one statement; a key the run lacks is absent.
async fn node_statuses(
    transaction: ControlTransaction,
    run_id: Uuid,
    keys: &[&str],
) -> Result<(ControlTransaction, BTreeMap<String, NodeRow>), ControlError> {
    if keys.is_empty() {
        return Ok((transaction, BTreeMap::new()));
    }
    let listed = listed(&transaction);
    let (transaction, rows) = query(
        transaction,
        &format!("SELECT node_key, status FROM sqb_run_nodes WHERE run_id=$2 AND kind='node' AND node_key IN ({listed})"),
        vec![Parameter::Json(json!(keys)), Parameter::Id(run_id)],
    )
    .await?;
    let nodes = rows
        .into_iter()
        .filter_map(|row| {
            Some((
                row.get("node_key")?.as_str()?.to_owned(),
                NodeRow {
                    status: row.get("status")?.as_str()?.to_owned(),
                    transition: None,
                    rows_so_far: None,
                    changed: 0,
                },
            ))
        })
        .collect();
    Ok((transaction, nodes))
}

/// The node a start or finish changes and the row columns it writes at `now`, as `project_node` writes them; `finished_storage_id` is `true` for a finish, which records its own event there.
fn transition(change: &RunChange, now: DateTime<Utc>) -> Result<(&str, Value), ControlError> {
    match change {
        RunChange::NodeStarted { node_key } => Ok((
            node_key,
            json!({"status": NODE_RUNNING, "ended_at": null, "rows_affected": null, "table_rows": null, "no_change_reason": null,
                "error_code": null, "skipped_because_of": null, "action": null, "warning_count": 0, "finished_storage_id": false}),
        )),
        RunChange::NodeFinished {
            node_key,
            outcome,
            rows_affected,
            table_rows,
            no_change_reason,
            error_code,
            skipped_because_of,
            action,
            warnings,
            ..
        } => Ok((
            node_key,
            json!({"status": outcome.as_str(), "ended_at": stamp(now), "rows_affected": rows_affected, "table_rows": table_rows,
                "no_change_reason": no_change_reason, "error_code": error_code, "skipped_because_of": skipped_because_of,
                "action": action.map(NodeAction::as_str), "warning_count": i64::try_from(warnings.len()).unwrap_or(i64::MAX),
                "finished_storage_id": true}),
        )),
        _ => Err(ControlError::Invalid(
            "node projection requires a node event".into(),
        )),
    }
}

/// Move one node of `counts` from status `from` to `to`, refusing a count that would go missing or negative, as `project_node` does.
fn moved(counts: &mut BTreeMap<String, i64>, (from, to): (&str, &str)) -> Result<(), ControlError> {
    let old = counts
        .get_mut(from)
        .ok_or_else(|| ControlError::Invalid("node counter is missing".into()))?;
    *old -= 1;
    if *old < 0 {
        return Err(ControlError::Invalid("node counter is negative".into()));
    }
    if *old == 0 {
        counts.remove(from);
    }
    *counts.entry(to.into()).or_default() += 1;
    Ok(())
}

/// `time` as the store keeps it: microsecond RFC 3339 text, which PostgreSQL reads as a timestamp.
fn stamp(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Micros, true)
}

/// The values of the JSON array bound at `$1`, as a list to match against.
fn listed(transaction: &ControlTransaction) -> &'static str {
    if transaction.is_postgres() {
        "SELECT jsonb_array_elements_text(CAST($1 AS JSONB))"
    } else {
        "SELECT value FROM json_each($1)"
    }
}

/// The JSON array of objects bound at `parameter` as rows named `j` with `columns`: a record set on PostgreSQL, and on SQLite a materialized table so each row is looked up once.
fn recordset(
    transaction: &ControlTransaction,
    columns: &[(&str, &str)],
    parameter: &str,
) -> (String, String) {
    if transaction.is_postgres() {
        let fields: Vec<String> = columns
            .iter()
            .map(|(name, kind)| format!("{name} {kind}"))
            .collect();
        (
            String::new(),
            format!(
                "jsonb_to_recordset(CAST({parameter} AS JSONB)) AS j({})",
                fields.join(", ")
            ),
        )
    } else {
        let fields: Vec<String> = columns
            .iter()
            .map(|(name, _)| format!("json_extract(value, '$.{name}') AS {name}"))
            .collect();
        (
            format!(
                "WITH j AS MATERIALIZED (SELECT {} FROM json_each({parameter})) ",
                fields.join(", ")
            ),
            "j".to_owned(),
        )
    }
}
