//! A run's many node finishes publish in a fixed number of statements, so ending a large group fits well inside the scheduler's lease.

use crate::run_core::runs::types::RunChangeKind;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::run_core::runs::_helpers::lifecycle::events::append_run_progresses;
use crate::run_core::runs::_helpers::lifecycle::projection::project_run_state;
use crate::run_core::runs::_helpers::lifecycle::publish_change::change_payload;
use dagnet_server::changes::models::Change;
use dagnet_server::runs::constants::{NODE_PENDING, NODE_RUNNING};

use crate::run_core::runs::models::{ChangeView, FinishedNodeView, JobGroupRun};
use crate::run_core::runs::types::{ChangeRequestFields, RunHost, RunRequestFields};
use dagnet_server::runs::models::RunOutcome;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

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

/// A skipped member has not launched, so none of its node facts has a worker claim.
pub(crate) async fn publish_node_finishes<H: RunHost>(
    transaction: ControlTransaction,
    run_id: Uuid,
    changes: Vec<H::Change>,
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) =
        publish_finishes::<H>(transaction, run_id, (changes, Vec::new())).await?;
    Ok(transaction)
}

/// A virtual parent holds pool slots but never a worker or a node write claim. Append its verdict with the node facts and keep the retry and alert in the same fenced transaction.
pub(crate) async fn publish_group_end<H: RunHost>(
    transaction: ControlTransaction,
    parent: &JobGroupRun<H::Request>,
    (nodes, tail): (Vec<H::Change>, Vec<H::Change>),
    origin: Option<&str>,
) -> Result<ControlTransaction, ControlError> {
    let run_id = parent.request_json.run_id();
    let (mut transaction, changes) =
        publish_finishes::<H>(transaction, run_id, (nodes, tail)).await?;
    transaction.changes.insert(Change::Run(run_id));
    for (request, cursor) in changes {
        transaction =
            project_run_state::<H, _>(transaction, (&request, &parent.state), cursor).await?;
        if let ChangeView::Finished { outcome, .. } = request.change().view() {
            (transaction, _) = query(
                transaction,
                "DELETE FROM {prefix}concurrency_slots WHERE run_id=$1",
                vec![Parameter::Id(run_id)],
            )
            .await?;
            if outcome == RunOutcome::Failed {
                (transaction, _) =
                    crate::run_core::runs::_helpers::lifecycle::retries::queue_retry::<H>(
                        transaction,
                        run_id,
                    )
                    .await?;
                transaction = H::run_failed(transaction, (&request, outcome), origin).await?;
            }
        }
    }
    Ok(transaction)
}

async fn publish_finishes<H: RunHost>(
    transaction: ControlTransaction,
    run_id: Uuid,
    (changes, tail): (Vec<H::Change>, Vec<H::Change>),
) -> Result<(ControlTransaction, Vec<(H::ChangeRequest, i64)>), ControlError> {
    let count = changes.len();
    let requests: Vec<H::ChangeRequest> = changes
        .into_iter()
        .chain(tail)
        .map(|change| {
            let event_id = Uuid::new_v5(
                &run_id,
                &serde_json::to_vec(&change)
                    .map_err(|error| ControlError::Invalid(error.to_string()))?,
            );
            Ok(H::ChangeRequest::server_change(
                event_id,
                (run_id, None),
                change,
            ))
        })
        .collect::<Result<_, ControlError>>()?;
    let events: Vec<(Uuid, &str, Value)> = requests
        .iter()
        .map(|request| {
            (
                request.event_id(),
                request.change().event_type(),
                change_payload(request),
            )
        })
        .collect();
    let (transaction, cursors) = append_run_progresses::<H>(transaction, run_id, events).await?;
    let finishes: Vec<Value> = requests
        .iter()
        .zip(&cursors)
        .take(count)
        .map(|(request, cursor)| finish_row(request.change(), *cursor))
        .collect::<Result<_, _>>()?;
    let transaction = project_finishes(transaction, run_id, finishes).await?;
    Ok((
        transaction,
        requests.into_iter().zip(cursors).skip(count).collect(),
    ))
}

async fn project_finishes(
    transaction: ControlTransaction,
    run_id: Uuid,
    finishes: Vec<Value>,
) -> Result<ControlTransaction, ControlError> {
    let count = finishes.len();
    if count == 0 {
        return Ok(transaction);
    }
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
        "{finishes_sql}UPDATE {{prefix}}run_nodes AS n SET status=j.status, ended_at=$2, rows_affected=j.rows_affected, error_code=j.error_code, \
         skipped_because_of=j.skipped_because_of, table_rows=j.table_rows, no_change_reason=j.no_change_reason, action=j.action, \
         changed_storage_id=j.storage_id, finished_storage_id=j.storage_id, warning_count=j.warning_count FROM {source} \
         WHERE n.run_id=$3 AND n.kind='node' AND n.node_key=j.node_key AND n.status IN ('{NODE_PENDING}', '{NODE_RUNNING}') \
         RETURNING 1 AS updated"),
        vec![Parameter::Json(Value::Array(finishes)), Parameter::Time(now), Parameter::Id(run_id)]).await?;
    if updated.len() != count {
        return Err(ControlError::Invalid(
            "node change is inconsistent with its current outcome".into(),
        ));
    }
    Ok(transaction)
}

/// One finished node's row as `publish_node_finishes` writes it, as `project_node` would store the same finish.
fn finish_row(change: &impl RunChangeKind, cursor: i64) -> Result<Value, ControlError> {
    let ChangeView::NodeFinished(FinishedNodeView {
        node_key,
        outcome,
        rows_affected,
        table_rows,
        no_change_reason,
        error_code,
        skipped_because_of,
        action,
        warning_count,
        ..
    }) = change.view()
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
        "action": action,
        "warning_count": i64::try_from(warning_count).unwrap_or(i64::MAX),
        "storage_id": cursor,
    }))
}
