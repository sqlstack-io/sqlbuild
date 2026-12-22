use crate::run_output::constants::NODE_LOG_MESSAGE_BYTES;
use crate::runs::_helpers::stopping_steps::stopping_steps;
use crate::runs::constants::NODES_PER_STATEMENT;
use crate::runs::models::{Projection, RunOutcome};
use crate::runs::types::StopEvent;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use serde_json::json;
use std::collections::BTreeMap;
use uuid::Uuid;
/// Update the run from one stored fact, without releasing or recreating physical ownership.
pub async fn project_state<E: StopEvent>(
    mut transaction: ControlTransaction,
    (run_id, event_id, cursor): (Uuid, Uuid, i64),
    projection: Projection<'_>,
    blocked_member: impl AsyncFnOnce(
        ControlTransaction,
        Uuid,
    ) -> Result<(ControlTransaction, bool), ControlError>,
) -> Result<ControlTransaction, ControlError> {
    let now = transaction.now;
    match projection {
        Projection::Planned => {
            let counts;
            (transaction, counts) = count_nodes(transaction, run_id).await?;
            (transaction, _) = query(
                transaction,
                "UPDATE {prefix}runs SET node_counts_json=$1, node_set_storage_id=$3 WHERE run_id=$2",
                vec![
                    Parameter::Json(json!(counts)),
                    Parameter::Id(run_id),
                    Parameter::Integer(cursor),
                ],
            )
            .await?;
        }
        Projection::Log {
            node_key,
            level,
            message,
        } => {
            if message.len() > NODE_LOG_MESSAGE_BYTES {
                return Err(ControlError::Invalid(
                    "a ctx.log message is longer than its limit".into(),
                ));
            }
            (transaction, _) = query(
                transaction,
                "INSERT INTO {prefix}run_node_logs (run_id, event_id, node_key, level, message, logged_at) \
                 VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (run_id, event_id) DO NOTHING",
                vec![
                    Parameter::Id(run_id),
                    Parameter::Id(event_id),
                    Parameter::Text(node_key.to_owned()),
                    Parameter::Text(level.into()),
                    Parameter::Text(message.to_owned()),
                    Parameter::Time(now),
                ],
            )
            .await?;
        }
        Projection::Progress {
            node_key,
            rows_so_far,
        } => {
            (transaction, _) = query(
                transaction,
                "UPDATE {prefix}run_nodes SET rows_so_far=$1, changed_storage_id=$4 WHERE run_id=$2 AND node_key=$3 \
                 AND kind='node' AND status='running'",
                vec![
                    Parameter::Integer(rows_so_far),
                    Parameter::Id(run_id),
                    Parameter::Text(node_key.to_owned()),
                    Parameter::Integer(cursor),
                ],
            )
            .await?;
        }
        Projection::Launched => {
            (transaction, _) = query(transaction,
                "UPDATE {prefix}runs SET status=CASE WHEN status='queued' THEN 'launched' ELSE status END, launched_at=COALESCE(launched_at,$1) WHERE run_id=$2",
                vec![Parameter::Time(now), Parameter::Id(run_id)]).await?;
        }
        Projection::Started => {
            (transaction, _) = query(transaction,
                "UPDATE {prefix}runs SET status='running', launched_at=COALESCE(launched_at,$1), started_at=$1 WHERE run_id=$2",
                vec![Parameter::Time(now), Parameter::Id(run_id)]).await?;
        }
        Projection::Unresponsive | Projection::Recovered => {
            let status = if matches!(projection, Projection::Unresponsive) {
                "unresponsive"
            } else {
                "running"
            };
            (transaction, _) = query(
                transaction,
                "UPDATE {prefix}runs SET status=$1 WHERE run_id=$2",
                vec![Parameter::Text(status.into()), Parameter::Id(run_id)],
            )
            .await?;
        }
        Projection::CancelRequested => {
            (transaction, _) = query(
                transaction,
                "UPDATE {prefix}runs SET cancel_requested_at=$1 WHERE run_id=$2",
                vec![Parameter::Time(now), Parameter::Id(run_id)],
            )
            .await?;
        }
        Projection::WorkerLost { external, lost } => {
            return lost_worker::<E>(transaction, run_id, cursor, (external, lost)).await;
        }
        Projection::Finished {
            outcome,
            reason,
            check_blocked,
        } => {
            let cancelled = outcome == RunOutcome::Cancelled;
            (transaction, _) = query(transaction,
                "UPDATE {prefix}run_nodes SET status=CASE WHEN status='running' THEN $1 ELSE $2 END, ended_at=$3, changed_storage_id=$5 \
                 WHERE run_id=$4 AND kind='node' AND status IN ('pending','running')",
                vec![Parameter::Text(if cancelled { "cancelled" } else { "failed" }.into()),
                    Parameter::Text(if cancelled { "cancelled" } else { "not_run" }.into()), Parameter::Time(now), Parameter::Id(run_id),
                    Parameter::Integer(cursor)]).await?;
            let counts;
            (transaction, counts) = count_nodes(transaction, run_id).await?;
            let mut status = outcome;
            if status == RunOutcome::Failed && check_blocked && counts.contains_key("skipped") {
                let blocked;
                (transaction, blocked) = blocked_member(transaction, run_id).await?;
                if blocked {
                    status = RunOutcome::Blocked;
                }
            }
            (transaction, _) = query(
                transaction,
                "UPDATE {prefix}runs SET status=$1, status_reason=$2, ended_at=$3, node_counts_json=$5, last_event_storage_id=$6 WHERE run_id=$4",
                vec![
                    Parameter::Text(status.as_str().into()),
                    Parameter::OptionalText((!reason.is_empty()).then(|| reason.to_owned())),
                    Parameter::Time(now),
                    Parameter::Id(run_id),
                    Parameter::Json(json!(counts)),
                    Parameter::Integer(cursor),
                ],
            )
            .await?;
        }
    }
    Ok(transaction)
}

/// How many of the run's nodes are in each status.
async fn count_nodes(
    transaction: ControlTransaction,
    run_id: uuid::Uuid,
) -> Result<(ControlTransaction, BTreeMap<String, i64>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT status, COUNT(*) AS count FROM {prefix}run_nodes WHERE run_id=$1 AND kind='node' GROUP BY status",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let counts: BTreeMap<String, i64> = rows
        .into_iter()
        .filter_map(|row| {
            Some((
                row.get("status")?.as_str()?.into(),
                row.get("count")?.as_i64()?,
            ))
        })
        .collect();
    Ok((transaction, counts))
}

async fn lost_worker<E: StopEvent>(
    mut transaction: ControlTransaction,
    run_id: Uuid,
    cursor: i64,
    (external, lost): (&str, &str),
) -> Result<ControlTransaction, ControlError> {
    let now = transaction.now;
    let mut stopping;
    (transaction, stopping) = stopping_steps::<E>(transaction, &[run_id]).await?;
    let stopping: Vec<String> = stopping
        .remove(&run_id)
        .map(|steps| steps.into_keys().collect())
        .unwrap_or_default();
    for chunk in stopping.chunks(NODES_PER_STATEMENT) {
        (transaction, _) = query(
                    transaction,
                    &format!(
                        "UPDATE {{prefix}}run_nodes SET status='failed', error_code=$1, ended_at=$2, changed_storage_id=$4 \
                         WHERE run_id=$3 AND kind='node' AND status='running' AND node_key IN ({})",
                        Parameter::placeholders(5..=chunk.len() + 4)
                    ),
                    [
                        Parameter::Text(external.into()),
                        Parameter::Time(now),
                        Parameter::Id(run_id),
                        Parameter::Integer(cursor),
                    ]
                    .into_iter()
                    .chain(chunk.iter().cloned().map(Parameter::Text))
                    .collect(),
                )
                .await?;
    }
    (transaction, _) = query(
                transaction,
                "UPDATE {prefix}run_nodes SET status='failed', error_code=$1, ended_at=$2, changed_storage_id=$4 \
                 WHERE run_id=$3 AND kind='node' AND status='running'",
                vec![
                    Parameter::Text(lost.into()),
                    Parameter::Time(now),
                    Parameter::Id(run_id),
                    Parameter::Integer(cursor),
                ],
            )
            .await?;
    let counts;
    (transaction, counts) = count_nodes(transaction, run_id).await?;
    (transaction, _) = query(
        transaction,
        "UPDATE {prefix}runs SET node_counts_json=$1, last_event_storage_id=$3 WHERE run_id=$2",
        vec![
            Parameter::Json(json!(counts)),
            Parameter::Id(run_id),
            Parameter::Integer(cursor),
        ],
    )
    .await?;
    Ok(transaction)
}
