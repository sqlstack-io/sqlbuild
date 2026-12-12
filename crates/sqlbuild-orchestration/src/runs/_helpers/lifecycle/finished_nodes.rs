//! A run's many node finishes publish in a fixed number of statements, so ending a large group fits well inside the scheduler's lease.

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::runs::_helpers::lifecycle::events::append_run_progresses;
use crate::runs::_helpers::lifecycle::projection::count_nodes;
use crate::runs::_helpers::lifecycle::publish_change::change_payload;
use crate::runs::constants::{NODE_PENDING, NODE_RUNNING};
use crate::runs::models::{NodeAction, RunChange, RunChangeRequest};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// The columns `publish_node_finishes` writes from each finish, with their PostgreSQL types.
const FINISH_COLUMNS: [(&str, &str); 10] = [
    ("node_key", "TEXT"),
    ("status", "TEXT"),
    ("rows_affected", "BIGINT"),
    ("table_rows", "BIGINT"),
    ("no_change_reason", "TEXT"),
    ("error_code", "TEXT"),
    ("skipped_because_of", "TEXT"),
    ("action", "TEXT"),
    ("warning_count", "BIGINT"),
    ("storage_id", "BIGINT"),
];

/// Publish `changes`, each a `NodeFinished` of run `run_id`, as `publish_change` publishes each one to a node that queues no retry, such as a group's node or a skipped member's: one event per node, the node rows, and the run's counts. Each node must be pending or running. On SQLite the finishes are a materialized table, so each one's node is looked up by key; inlined, SQLite would rescan every finish for each node.
pub(crate) async fn publish_node_finishes(
    transaction: ControlTransaction,
    run_id: Uuid,
    changes: Vec<RunChange>,
) -> Result<ControlTransaction, ControlError> {
    if changes.is_empty() {
        return Ok(transaction);
    }
    let (transaction, rows) = query(
        transaction,
        "SELECT worker_instance FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let claim_id: Option<Uuid> = serde_json::from_value(
        rows.first()
            .ok_or_else(|| ControlError::Invalid("run is missing".into()))?["worker_instance"]
            .clone(),
    )
    .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let requests: Vec<RunChangeRequest> = changes
        .into_iter()
        .map(|change| {
            let event_id = Uuid::new_v5(
                &run_id,
                &serde_json::to_vec(&change)
                    .map_err(|error| ControlError::Invalid(error.to_string()))?,
            );
            Ok(RunChangeRequest {
                event_id,
                run_id,
                claim_id,
                change,
            })
        })
        .collect::<Result<_, ControlError>>()?;
    let occurred_at = transaction.now;
    let events: Vec<(Uuid, &str, Value, DateTime<Utc>)> = requests
        .iter()
        .map(|request| {
            (
                request.event_id,
                request.change.event_type(),
                change_payload(request),
                occurred_at,
            )
        })
        .collect();
    let (transaction, cursors) = append_run_progresses(transaction, run_id, events).await?;
    let finishes: Vec<Value> = requests
        .iter()
        .zip(&cursors)
        .map(|(request, cursor)| finish_row(&request.change, *cursor))
        .collect::<Result<_, _>>()?;
    let (finishes_sql, source) = if transaction.is_postgres() {
        let fields: Vec<String> = FINISH_COLUMNS
            .iter()
            .map(|(name, kind)| format!("{name} {kind}"))
            .collect();
        (
            String::new(),
            format!(
                "jsonb_to_recordset(CAST($1 AS JSONB)) AS j({})",
                fields.join(", ")
            ),
        )
    } else {
        let fields: Vec<String> = FINISH_COLUMNS
            .iter()
            .map(|(name, _)| format!("json_extract(value, '$.{name}') AS {name}"))
            .collect();
        (
            format!(
                "WITH j AS MATERIALIZED (SELECT {} FROM json_each($1)) ",
                fields.join(", ")
            ),
            "j".to_owned(),
        )
    };
    let now = transaction.now;
    let (transaction, updated) = query(transaction, &format!(
        "{finishes_sql}UPDATE sqb_run_nodes AS n SET status=j.status, ended_at=$2, rows_affected=j.rows_affected, error_code=j.error_code, \
         skipped_because_of=j.skipped_because_of, table_rows=j.table_rows, no_change_reason=j.no_change_reason, action=j.action, \
         changed_storage_id=j.storage_id, finished_storage_id=j.storage_id, warning_count=j.warning_count FROM {source} \
         WHERE n.run_id=$3 AND n.kind='node' AND n.node_key=j.node_key AND n.status IN ('{NODE_PENDING}', '{NODE_RUNNING}') \
         RETURNING 1 AS updated"),
        vec![Parameter::Json(Value::Array(finishes)), Parameter::Time(now), Parameter::Id(run_id)]).await?;
    if updated.len() != requests.len() {
        return Err(ControlError::Invalid(
            "node change is inconsistent with its current outcome".into(),
        ));
    }
    let (transaction, counts) = count_nodes(transaction, run_id).await?;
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
    Ok(transaction)
}

/// One finished node's row as `publish_node_finishes` writes it, as `project_node` would store the same finish.
fn finish_row(change: &RunChange, cursor: i64) -> Result<Value, ControlError> {
    let RunChange::NodeFinished {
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
    } = change
    else {
        return Err(ControlError::Invalid(
            "a batched node finish must be a node-finished change".into(),
        ));
    };
    Ok(json!({
        "node_key": node_key,
        "status": outcome.as_str(),
        "rows_affected": rows_affected,
        "table_rows": table_rows,
        "no_change_reason": no_change_reason,
        "error_code": error_code,
        "skipped_because_of": skipped_because_of,
        "action": action.map(NodeAction::as_str),
        "warning_count": i64::try_from(warnings.len()).unwrap_or(i64::MAX),
        "storage_id": cursor,
    }))
}
