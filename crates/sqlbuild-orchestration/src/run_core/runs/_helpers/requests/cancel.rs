//! Cancellation derives scope and actor from durable execution inputs and live authentication.

use uuid::Uuid;

use crate::run_core::runs::main::groups::load_group::load_group;
use crate::run_core::runs::main::lifecycle::change_run_in::change_run_in;
use crate::run_core::runs::models::{CancelMemberRequest, RunAction};
use crate::run_core::runs::types::RunRequestFields;
use crate::run_core::runs::types::{ChangeRequestFields, RunChangeKind, RunHost};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::runs::models::RunAuthority;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlTransaction;
use dagnet_store::store::models::Parameter;

/// Publish `context`'s cancel of run `run_id` with its audit; a forced one only while the run is already being cancelled.
pub(crate) async fn request_cancel<H: RunHost>(
    transaction: ControlTransaction,
    context: &AuditContext,
    (run_id, event_id, reason): (Uuid, Uuid, &str),
    force: bool,
) -> Result<(ControlTransaction, bool), ControlError> {
    let actor: String = context.actor.clone();
    let reason: String = reason.to_owned();
    let change = if force {
        H::Change::force_cancel_requested(actor, reason)
    } else {
        H::Change::cancel_requested(actor, reason)
    };
    change_run_in::<H>(
        transaction,
        (
            RunAuthority::Operator(context),
            &H::ChangeRequest::server_change(event_id, (run_id, None), change),
        ),
        None,
    )
    .await
}

/// A person's cancel of member `job_key` of a group run, authorized on the member's own job: a queued member ends before it launches, a running one stops. A member that already ended is refused; a replay goes to the attempt it cancelled, even once the member was retried. Whether the cancel was new.
pub(crate) async fn cancel_member<H: RunHost>(
    transaction: ControlTransaction,
    credentials: (&AuditContext, Uuid),
    request: &CancelMemberRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT 1 FROM {prefix}runs WHERE run_id=$1 AND kind='group'",
        vec![Parameter::Id(request.job_group_run_id)],
    )
    .await?;
    if rows.is_empty() {
        H::authorize_action(transaction, credentials, RunAction::Cancel).await?;
        return Err(ControlError::Invalid("group run was not found".into()));
    }
    let (transaction, group) = load_group::<H>(transaction, request.job_group_run_id).await?;
    let job = &request.job_key;
    let member = group
        .children
        .iter()
        .find(|child| child.request_json.job_key() == Some(job.as_str()));
    let (transaction, context) = H::authorize_run(
        transaction,
        credentials,
        (
            member.map_or(&group.parent.request_json, |member| &member.request_json),
            RunAction::Cancel,
        ),
    )
    .await?;
    if request.reason.trim().is_empty() {
        return Err(ControlError::Invalid("member cancel needs a reason".into()));
    }
    let Some(member) = member else {
        return Err(group.no_member(job));
    };
    let (transaction, replayed) = query(
        transaction,
        "SELECT r.run_id FROM recall_events e JOIN {prefix}runs r ON e.invocation_id='scheduler/' || CAST(r.run_id AS TEXT) \
         WHERE e.event_id=$1 AND r.parent_run_id=$2 AND r.job_key=$3",
        vec![
            Parameter::Text(request.event_id.to_string()),
            Parameter::Id(request.job_group_run_id),
            Parameter::Text(job.clone()),
        ],
    )
    .await?;
    if let Some(row) = replayed.first() {
        let attempt: Uuid = serde_json::from_value(row["run_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        return request_cancel::<H>(
            transaction,
            &context,
            (attempt, request.event_id, &request.reason),
            request.force,
        )
        .await;
    }
    if member.state.status.is_terminal() {
        let status = serde_json::to_value(member.state.status)
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        return Err(ControlError::Invalid(format!(
            "{job} already ended {}; only a queued or running member can be cancelled",
            status.as_str().unwrap_or_default()
        )));
    }
    request_cancel::<H>(
        transaction,
        &context,
        (
            member.request_json.run_id(),
            request.event_id,
            &request.reason,
        ),
        request.force,
    )
    .await
}
