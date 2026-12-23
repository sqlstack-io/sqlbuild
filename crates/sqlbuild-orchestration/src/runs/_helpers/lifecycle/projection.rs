//! Lifecycle projections and claim cleanup are part of the fact's transaction, never a later task.

use dagnet_server::runs::main::changes::project_state::project_state;

use dagnet_server::runs::models::Projection;
use uuid::Uuid;

use crate::run_core::runs::_helpers::lifecycle::checks::check_execution_history;
use crate::run_core::runs::_helpers::lifecycle::events::append_run_events;
use crate::run_core::runs::_helpers::lifecycle::nodes::{project_node, project_planned};
use dagnet_server::runs::main::retries::member_unfinished::member_unfinished;

use crate::runs::constants::{EXTERNAL_WORK_ERROR_CODE, WORKER_LOST_ERROR_CODE};
use crate::runs::models::{RunChange, RunChangeRequest, RunRequest};
use dagnet_server::runs::main::claims::release_nodes::release_nodes;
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
            "UPDATE {prefix}runs SET container_id=$1 WHERE run_id=$2 AND worker_instance IS NOT NULL",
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
            append_run_events::<crate::runs::models::SqlRunHost>,
            request.run_id,
            Some(node_keys),
        )
        .await?;
    }
    if matches!(request.change, RunChange::Finished { .. }) {
        transaction = release_nodes(
            transaction,
            append_run_events::<crate::runs::models::SqlRunHost>,
            request.run_id,
            None,
        )
        .await?;
    }
    Ok(transaction)
}

/// Reconstruct derived status only, without releasing or recreating live physical ownership.
pub(crate) async fn project_run_state(
    mut transaction: ControlTransaction,
    (request, state): (&RunChangeRequest, &ChangingRun),
    cursor: i64,
) -> Result<ControlTransaction, ControlError> {
    let projection = match &request.change {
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
        | RunChange::NodesHeldBack { .. } => return Ok(transaction),
        RunChange::NodeStarted { .. } | RunChange::NodeFinished { .. } => {
            return project_node(transaction, (request, &state.node_counts_json), cursor).await;
        }
        RunChange::Planned { node_keys } => {
            transaction = project_planned::<crate::runs::models::SqlRunHost>(
                transaction,
                (request.run_id, node_keys),
            )
            .await?;
            Projection::Planned
        }
        RunChange::NodeLog {
            node_key,
            level,
            message,
        } => Projection::Log {
            node_key,
            level: level.as_str(),
            message,
        },
        RunChange::NodeProgress {
            node_key,
            rows_so_far,
        } => Projection::Progress {
            node_key,
            rows_so_far: *rows_so_far,
        },
        RunChange::AuditFailuresIgnored { count } => {
            (transaction, _) = query(
                transaction,
                "UPDATE {prefix}runs SET ignored_audit_failures=$1 WHERE run_id=$2",
                vec![
                    Parameter::Integer(i64::from(*count)),
                    Parameter::Id(request.run_id),
                ],
            )
            .await?;
            return Ok(transaction);
        }
        RunChange::Launched { .. } => Projection::Launched,
        RunChange::Started => Projection::Started,
        RunChange::Unresponsive => Projection::Unresponsive,
        RunChange::Recovered => Projection::Recovered,
        RunChange::CancelRequested { .. } => Projection::CancelRequested,
        RunChange::WorkerLost { .. } => Projection::WorkerLost {
            external: EXTERNAL_WORK_ERROR_CODE,
            lost: WORKER_LOST_ERROR_CODE,
        },
        RunChange::Finished {
            outcome,
            reason,
            exit_code,
            ..
        } => Projection::Finished {
            outcome: *outcome,
            reason,
            check_blocked: state.cancel_requested_at.is_none() && *exit_code == Some(0),
        },
    };
    project_state::<RunChangeRequest>(
        transaction,
        (request.run_id, request.event_id, cursor),
        projection,
        blocked_member,
    )
    .await
}

/// Whether a failed group member, whose command exited 0, left nothing unfinished of its own: none of its checks failed or was left running by a lost worker, and every node it did not build was skipped because another member's node did not succeed. A node skipped without a cause keeps the member failed, even when a retry counts it as finished.
async fn blocked_member(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT r.request_json FROM {prefix}runs r WHERE r.run_id=$1 AND r.parent_run_id IS NOT NULL \
         AND NOT EXISTS (SELECT 1 FROM {prefix}run_nodes c WHERE c.run_id=r.run_id AND c.kind<>'node' AND c.status IN ('failed','running')) \
         AND NOT EXISTS (SELECT 1 FROM {prefix}run_nodes s WHERE s.run_id=r.run_id AND s.kind='node' AND s.status='skipped' AND s.skipped_because_of IS NULL)",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        return Ok((transaction, false));
    };
    let source: RunRequest = serde_json::from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, own) =
        member_unfinished(transaction, source.run_id, &source.selection).await?;
    Ok((transaction, own.is_empty()))
}
