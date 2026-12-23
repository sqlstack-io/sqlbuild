//! Publish facts atomically; launch observations never project state or release physical ownership.

use crate::run_core::runs::types::RunChangeKind;
use serde_json::{Value, json};

use crate::platform::types::PlatformEvent;
use crate::run_core::runs::_helpers::lifecycle::events::{append_run_event, append_run_progress};
use crate::run_core::runs::_helpers::lifecycle::projection::project_change;
use crate::run_core::runs::constants::{EXTERNAL_WORK_ERROR_CODE, WORKER_LOST_ERROR_CODE};
use crate::run_core::runs::models::{NodeOutcome, RunReasonCode};
use crate::runs::_helpers::lifecycle::retries::{
    QueuedRetry, cancel_queued_retries, queue_node_retry, queue_retry, record_member_recovery,
};
use crate::runs::_helpers::lifecycle::run_failure::publish_run_failure;
use crate::runs::_helpers::requests::member_retry::resume_held;
use crate::runs::models::{RunChange, RunChangeRequest};
use crate::store_recall::main::append_control_event::append_control_event;
use dagnet_server::events::models::ControlEvent;
use dagnet_server::runs::models::ChangingRun;
use dagnet_server::runs::models::RunOutcome;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// A change's event payload; node and check events also name their node for Recall's resource columns.
pub(in crate::runs) fn change_payload(request: &RunChangeRequest) -> Value {
    let mut payload = json!({"change": request});
    if let Some((kind, name)) = request
        .change
        .node_key()
        .and_then(|key| key.split_once(':'))
    {
        payload["resource_kind"] = json!(kind);
        payload["resource_name"] = json!(name);
    }
    payload
}

/// `origin` is the address people reach the UI at, which a run failure links under. A member ended `blocked` is not retried and raises no `run_failed`: the member whose failure held it back does. It raises `run_blocked`, naming that member, for sensors that ask for it.
pub(crate) async fn publish_change(
    transaction: ControlTransaction,
    (request, state): (&RunChangeRequest, &ChangingRun),
    origin: Option<&str>,
) -> Result<ControlTransaction, ControlError> {
    let ids = (request.run_id, request.event_id);
    let (kind, payload) = (request.change.event_type(), change_payload(request));
    let (mut transaction, cursor) = if request.change.is_progress() {
        append_run_progress::<crate::runs::models::SqlRunHost>(transaction, ids, kind, payload)
            .await?
    } else {
        append_run_event::<crate::runs::models::SqlRunHost>(transaction, ids, kind, payload).await?
    };
    if let (RunChange::LaunchFailed { code }, Some(claim_id)) = (&request.change, request.claim_id)
    {
        let platform = PlatformEvent::LaunchFailed {
            run_id: request.run_id,
            claim_id,
            code: code.clone(),
        };
        let occurred_at = transaction.now;
        let outcome;
        (transaction, outcome) = append_control_event(
            transaction,
            ControlEvent {
                event_id: uuid::Uuid::new_v5(&request.event_id, b"platform-launch-failed"),
                invocation_id: format!("platform/{}", request.run_id),
                event_type: platform.event_type(),
                producer: "platform",
                occurred_at,
                run_id: Some(request.run_id),
                payload: json!({"platform": platform}),
            },
        )
        .await?;
        if outcome.conflict.is_some() {
            return Err(ControlError::Invalid(
                "launch failure conflicts with a durable fact".into(),
            ));
        }
        return Ok(transaction);
    }
    let mut transaction =
        project_change::<crate::runs::models::SqlRunHost, _>(transaction, (request, state), cursor)
            .await?;
    let mut held_back_by_another_member = false;
    let mut superseded = false;
    if matches!(request.change, RunChange::Finished { .. }) {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT status, parent_run_id, (SELECT COUNT(*) FROM {prefix}runs WHERE rerun_of_run_id=$1 AND parent_run_id IS NOT NULL) AS successors FROM {prefix}runs WHERE run_id=$1",
            vec![Parameter::Id(request.run_id)],
        )
        .await?;
        let row = rows
            .first()
            .ok_or_else(|| ControlError::Invalid("finished run is missing".into()))?;
        if !row["parent_run_id"].is_null() {
            transaction = resume_held(transaction, request.run_id).await?;
        }
        superseded = row["successors"] != 0;
        held_back_by_another_member = row["status"] == RunOutcome::Blocked.as_str();
    }
    match request.change {
        RunChange::Finished { .. } if superseded => {}
        RunChange::Finished {
            outcome: outcome @ RunOutcome::Failed,
            ..
        } => {
            if held_back_by_another_member {
                let next_attempts;
                (transaction, next_attempts) = query(
                    transaction,
                    "SELECT run_id FROM {prefix}runs WHERE rerun_of_run_id=$1",
                    vec![Parameter::Id(request.run_id)],
                )
                .await?;
                if next_attempts.is_empty() {
                    transaction =
                        publish_run_failure(transaction, (request, RunOutcome::Blocked), origin)
                            .await?;
                }
            } else {
                let retried;
                (transaction, retried) = queue_retry(transaction, request.run_id).await?;
                if retried != QueuedRetry::Member {
                    transaction =
                        publish_run_failure(transaction, (request, outcome), origin).await?;
                }
            }
        }
        RunChange::Finished {
            outcome: RunOutcome::Success | RunOutcome::Warn,
            ..
        } => {
            transaction = record_member_recovery(transaction, request.run_id).await?;
        }
        RunChange::CancelRequested { .. } => {
            transaction = cancel_queued_retries(transaction, request.run_id).await?;
        }
        RunChange::NodeFinished {
            ref node_key,
            outcome: NodeOutcome::Failed,
            ..
        } => {
            transaction =
                queue_node_retry(transaction, (request.run_id, request.event_id), node_key).await?;
        }
        _ => {}
    }
    if matches!(request.change, RunChange::WorkerLost { .. }) {
        (transaction, _) = query(
            transaction,
            "UPDATE {prefix}run_nodes SET finished_storage_id=$1 WHERE run_id=$2 AND kind='node' \
             AND status='failed' AND error_code IN ($3,$4) AND finished_storage_id IS NULL",
            vec![
                Parameter::Integer(cursor),
                Parameter::Id(request.run_id),
                Parameter::Text(WORKER_LOST_ERROR_CODE.into()),
                Parameter::Text(EXTERNAL_WORK_ERROR_CODE.into()),
            ],
        )
        .await?;
    }
    if let Some((node_key, _)) = request.change.finished_node() {
        (transaction, _) = query(
            transaction,
            "UPDATE {prefix}run_nodes SET finished_storage_id=$1 WHERE run_id=$2 AND node_key=$3",
            vec![
                Parameter::Integer(cursor),
                Parameter::Id(request.run_id),
                Parameter::Text(node_key.into()),
            ],
        )
        .await?;
    }
    let mut cancel_unstarted = matches!(request.change, RunChange::CancelRequested { .. })
        && state.worker_instance.is_none();
    if cancel_unstarted {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT kind FROM {prefix}runs WHERE run_id=$1",
            vec![Parameter::Id(request.run_id)],
        )
        .await?;
        cancel_unstarted = rows.first().and_then(|row| row["kind"].as_str()) != Some("group");
    }
    if cancel_unstarted {
        let terminal = RunChangeRequest {
            event_id: uuid::Uuid::new_v5(&request.event_id, b"cancelled-before-launch"),
            run_id: request.run_id,
            claim_id: None,
            change: RunChange::Finished {
                outcome: RunOutcome::Cancelled,
                reason: "cancelled before launch".into(),
                reason_code: Some(RunReasonCode::Cancelled),
                exit_code: None,
                help: None,
            },
        };
        let (transaction, cursor) = append_run_event::<crate::runs::models::SqlRunHost>(
            transaction,
            (terminal.run_id, terminal.event_id),
            terminal.change.event_type(),
            json!({"change": terminal}),
        )
        .await?;
        return project_change::<crate::runs::models::SqlRunHost, _>(
            transaction,
            (&terminal, state),
            cursor,
        )
        .await;
    }
    if matches!(
        request.change,
        RunChange::WorkerLost { .. } | RunChange::Finished { .. }
    ) {
        return Ok(transaction);
    }
    let (transaction, _) = query(
        transaction,
        "UPDATE {prefix}runs SET last_event_storage_id=$1 WHERE run_id=$2",
        vec![Parameter::Integer(cursor), Parameter::Id(request.run_id)],
    )
    .await?;
    Ok(transaction)
}
