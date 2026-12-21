//! Lifecycle projections and claim cleanup are part of the fact's transaction, never a later task.

use std::collections::BTreeMap;

use serde_json::json;
use uuid::Uuid;

use crate::run_output::constants::NODE_LOG_MESSAGE_BYTES;
use crate::runs::_helpers::lifecycle::checks::check_execution_history;
use crate::runs::_helpers::lifecycle::events::append_run_events;
use crate::runs::_helpers::lifecycle::nodes::{project_node, project_planned};
use crate::runs::_helpers::lifecycle::retries::member_unfinished;
use crate::runs::constants::{EXTERNAL_WORK_ERROR_CODE, WORKER_LOST_ERROR_CODE};
use crate::runs::models::{RunChange, RunChangeRequest, RunOutcome, RunRequest};
use dagnet_server::runs::constants::NODES_PER_STATEMENT;
use dagnet_server::runs::main::claims::release_nodes::release_nodes;
use dagnet_server::runs::main::liveness::stopping_steps::stopping_steps;
use dagnet_server::runs::models::ChangingRun;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// `cursor` is the storage ID of the change's own event, which each node row the change writes records.
pub(crate) async fn project_change(
    transaction: ControlTransaction,
    (request, state): (&RunChangeRequest, &ChangingRun),
    cursor: i64,
) -> Result<ControlTransaction, ControlError> {
    if matches!(
        request.change,
        RunChange::CheckStarted { .. } | RunChange::CheckFinished { .. }
    ) {
        return check_execution_history(transaction, request).await;
    }
    let mut transaction = project_run_state(transaction, (request, state), cursor).await?;
    if let RunChange::Launched { container_id } = &request.change {
        (transaction, _) = query(
            transaction,
            "UPDATE sqb_runs SET container_id=$1 WHERE run_id=$2 AND worker_instance IS NOT NULL",
            vec![
                Parameter::OptionalText(container_id.clone()),
                Parameter::Id(request.run_id),
            ],
        )
        .await?;
    }
    if let RunChange::ClaimsReleased { node_keys } = &request.change {
        transaction = release_nodes(
            transaction,
            append_run_events,
            request.run_id,
            Some(node_keys),
        )
        .await?;
    }
    if matches!(request.change, RunChange::Finished { .. }) {
        transaction = release_nodes(transaction, append_run_events, request.run_id, None).await?;
        for statement in [
            "DELETE FROM sqb_concurrency_slots WHERE run_id=$1",
            "UPDATE sqb_runs SET worker_instance=NULL, container_id=NULL, claimed_at=NULL, \
             last_heartbeat_at=NULL WHERE run_id=$1",
        ] {
            (transaction, _) =
                query(transaction, statement, vec![Parameter::Id(request.run_id)]).await?;
        }
    }
    Ok(transaction)
}

/// Reconstruct derived status only, without releasing or recreating live physical ownership.
pub(crate) async fn project_run_state(
    mut transaction: ControlTransaction,
    (request, state): (&RunChangeRequest, &ChangingRun),
    cursor: i64,
) -> Result<ControlTransaction, ControlError> {
    let now = transaction.now;
    match &request.change {
        RunChange::LaunchFailed { .. }
        | RunChange::LaunchRetrying { .. }
        | RunChange::LaunchInterrupted { .. }
        | RunChange::ForceCancelRequested { .. }
        | RunChange::WorkerSignalled { .. }
        | RunChange::NodeStopping { .. }
        | RunChange::CheckStarted { .. }
        | RunChange::CheckFinished { .. }
        | RunChange::Compiled { .. }
        | RunChange::ClaimsReleased { .. }
        | RunChange::SinkDeliveries { .. }
        | RunChange::WarehouseUser { .. }
        | RunChange::UntaggedStatements { .. }
        | RunChange::WarehouseDeadline { .. }
        | RunChange::LostRunBlockCleared { .. }
        | RunChange::StatementsConfirmedStopped { .. }
        | RunChange::NodesHeldBack { .. } => {}
        RunChange::NodeStarted { .. } | RunChange::NodeFinished { .. } => {
            return project_node(transaction, (request, &state.node_counts_json), cursor).await;
        }
        RunChange::Planned { node_keys } => {
            transaction = project_planned(transaction, (request.run_id, node_keys)).await?;
            let counts;
            (transaction, counts) = count_nodes(transaction, request.run_id).await?;
            (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET node_counts_json=$1, node_set_storage_id=$3 WHERE run_id=$2",
                vec![
                    Parameter::Json(json!(counts)),
                    Parameter::Id(request.run_id),
                    Parameter::Integer(cursor),
                ],
            )
            .await?;
        }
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
            (transaction, _) = query(
                transaction,
                "INSERT INTO sqb_run_node_logs (run_id, event_id, node_key, level, message, logged_at) \
                 VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (run_id, event_id) DO NOTHING",
                vec![
                    Parameter::Id(request.run_id),
                    Parameter::Id(request.event_id),
                    Parameter::Text(node_key.clone()),
                    Parameter::Text(level.as_str().into()),
                    Parameter::Text(message.clone()),
                    Parameter::Time(now),
                ],
            )
            .await?;
        }
        RunChange::NodeProgress {
            node_key,
            rows_so_far,
        } => {
            (transaction, _) = query(
                transaction,
                "UPDATE sqb_run_nodes SET rows_so_far=$1, changed_storage_id=$4 WHERE run_id=$2 AND node_key=$3 \
                 AND kind='node' AND status='running'",
                vec![
                    Parameter::Integer(*rows_so_far),
                    Parameter::Id(request.run_id),
                    Parameter::Text(node_key.clone()),
                    Parameter::Integer(cursor),
                ],
            )
            .await?;
        }
        RunChange::AuditFailuresIgnored { count } => {
            (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET ignored_audit_failures=$1 WHERE run_id=$2",
                vec![
                    Parameter::Integer(i64::from(*count)),
                    Parameter::Id(request.run_id),
                ],
            )
            .await?;
        }
        RunChange::Launched { .. } => {
            (transaction, _) = query(transaction,
                "UPDATE sqb_runs SET status=CASE WHEN status='queued' THEN 'launched' ELSE status END, launched_at=COALESCE(launched_at,$1) WHERE run_id=$2",
                vec![Parameter::Time(now), Parameter::Id(request.run_id)]).await?;
        }
        RunChange::Started => {
            (transaction, _) = query(transaction,
                "UPDATE sqb_runs SET status='running', launched_at=COALESCE(launched_at,$1), started_at=$1 WHERE run_id=$2",
                vec![Parameter::Time(now), Parameter::Id(request.run_id)]).await?;
        }
        RunChange::Unresponsive | RunChange::Recovered => {
            let status = if request.change == RunChange::Unresponsive {
                "unresponsive"
            } else {
                "running"
            };
            (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET status=$1 WHERE run_id=$2",
                vec![
                    Parameter::Text(status.into()),
                    Parameter::Id(request.run_id),
                ],
            )
            .await?;
        }
        RunChange::CancelRequested { .. } => {
            (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET cancel_requested_at=$1 WHERE run_id=$2",
                vec![Parameter::Time(now), Parameter::Id(request.run_id)],
            )
            .await?;
        }
        RunChange::WorkerLost { .. } => {
            let mut stopping;
            (transaction, stopping) = stopping_steps::<crate::runs::models::RunChangeRequest>(
                transaction,
                &[request.run_id],
            )
            .await?;
            let stopping: Vec<String> = stopping
                .remove(&request.run_id)
                .map(|steps| steps.into_keys().collect())
                .unwrap_or_default();
            for chunk in stopping.chunks(NODES_PER_STATEMENT) {
                (transaction, _) = query(
                    transaction,
                    &format!(
                        "UPDATE sqb_run_nodes SET status='failed', error_code=$1, ended_at=$2, changed_storage_id=$4 \
                         WHERE run_id=$3 AND kind='node' AND status='running' AND node_key IN ({})",
                        Parameter::placeholders(5..=chunk.len() + 4)
                    ),
                    [
                        Parameter::Text(EXTERNAL_WORK_ERROR_CODE.into()),
                        Parameter::Time(now),
                        Parameter::Id(request.run_id),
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
                "UPDATE sqb_run_nodes SET status='failed', error_code=$1, ended_at=$2, changed_storage_id=$4 \
                 WHERE run_id=$3 AND kind='node' AND status='running'",
                vec![
                    Parameter::Text(WORKER_LOST_ERROR_CODE.into()),
                    Parameter::Time(now),
                    Parameter::Id(request.run_id),
                    Parameter::Integer(cursor),
                ],
            )
            .await?;
            let counts;
            (transaction, counts) = count_nodes(transaction, request.run_id).await?;
            (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET node_counts_json=$1, last_event_storage_id=$3 WHERE run_id=$2",
                vec![
                    Parameter::Json(json!(counts)),
                    Parameter::Id(request.run_id),
                    Parameter::Integer(cursor),
                ],
            )
            .await?;
        }
        RunChange::Finished {
            outcome,
            reason,
            exit_code,
            ..
        } => {
            let cancelled = *outcome == RunOutcome::Cancelled;
            (transaction, _) = query(transaction,
                "UPDATE sqb_run_nodes SET status=CASE WHEN status='running' THEN $1 ELSE $2 END, ended_at=$3, changed_storage_id=$5 \
                 WHERE run_id=$4 AND kind='node' AND status IN ('pending','running')",
                vec![Parameter::Text(if cancelled { "cancelled" } else { "failed" }.into()),
                    Parameter::Text(if cancelled { "cancelled" } else { "not_run" }.into()), Parameter::Time(now), Parameter::Id(request.run_id),
                    Parameter::Integer(cursor)]).await?;
            let counts;
            (transaction, counts) = count_nodes(transaction, request.run_id).await?;
            let mut status = *outcome;
            if status == RunOutcome::Failed
                && state.cancel_requested_at.is_none()
                && *exit_code == Some(0)
                && counts.contains_key("skipped")
            {
                let blocked;
                (transaction, blocked) = blocked_member(transaction, request.run_id).await?;
                if blocked {
                    status = RunOutcome::Blocked;
                }
            }
            (transaction, _) = query(
                transaction,
                "UPDATE sqb_runs SET status=$1, status_reason=$2, ended_at=$3, node_counts_json=$5, last_event_storage_id=$6 WHERE run_id=$4",
                vec![
                    Parameter::Text(status.as_str().into()),
                    Parameter::OptionalText((!reason.is_empty()).then(|| reason.clone())),
                    Parameter::Time(now),
                    Parameter::Id(request.run_id),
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
pub(in crate::runs) async fn count_nodes(
    transaction: ControlTransaction,
    run_id: uuid::Uuid,
) -> Result<(ControlTransaction, BTreeMap<String, i64>), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT status, COUNT(*) AS count FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' GROUP BY status",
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

/// Whether a failed group member, whose command exited 0, left nothing unfinished of its own: none of its checks failed or was left running by a lost worker, and every node it did not build was skipped because another member's node did not succeed. A node skipped without a cause keeps the member failed, even when a retry counts it as finished.
async fn blocked_member(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT r.request_json FROM sqb_runs r WHERE r.run_id=$1 AND r.parent_run_id IS NOT NULL \
         AND NOT EXISTS (SELECT 1 FROM sqb_run_nodes c WHERE c.run_id=r.run_id AND c.kind<>'node' AND c.status IN ('failed','running')) \
         AND NOT EXISTS (SELECT 1 FROM sqb_run_nodes s WHERE s.run_id=r.run_id AND s.kind='node' AND s.status='skipped' AND s.skipped_because_of IS NULL)",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok((transaction, false));
    };
    let source: RunRequest = serde_json::from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, own) = member_unfinished(transaction, &source).await?;
    Ok((transaction, own.is_empty()))
}
