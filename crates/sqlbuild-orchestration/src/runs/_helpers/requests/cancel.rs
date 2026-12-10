//! Cancellation derives scope and actor from durable execution inputs and live authentication.

use uuid::Uuid;

use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::runs::_helpers::groups::context::load_group;
use crate::runs::_helpers::lifecycle::change_run::change_run_in;
use crate::runs::_helpers::requests::permissions::authorize_execution;
use crate::runs::models::{
    CancelMemberRequest, CancelRunRequest, RunAuthority, RunChange, RunChangeRequest, RunRequest,
};
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit, query::query};
use crate::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

pub(crate) async fn cancel_person_run(
    store: &ControlStore,
    credentials: (&AuditContext, Uuid),
    request: &CancelRunRequest,
) -> Result<bool, ControlError> {
    let (transaction, rows) = query(
        begin(store, TransactionMode::Write).await?,
        "SELECT request_json FROM sqb_runs WHERE run_id=$1",
        vec![Parameter::Id(request.run_id)],
    )
    .await?;
    let Some(source) = rows.into_iter().next() else {
        authorize_person(
            transaction,
            credentials,
            &PermissionScope::action(Action::RunCancel, None),
            DefaultRole::None,
        )
        .await?;
        return Err(ControlError::Invalid("run does not exist".into()));
    };
    let frozen: RunRequest = serde_json::from_value(source["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let (transaction, context) =
        authorize_execution(transaction, credentials, (&frozen, Action::RunCancel)).await?;
    let (transaction, applied) = request_cancel(
        transaction,
        &context,
        (request.run_id, request.event_id, &request.reason),
        request.force,
    )
    .await?;
    commit(transaction).await?;
    Ok(applied)
}

/// A person's cancel of member `job_key` of a group run, authorized on the member's own job: a queued member ends before it launches, a running one stops. A member that already ended is refused; a replay goes to the attempt it cancelled, even once the member was retried. Whether the cancel was new.
pub(crate) async fn cancel_member_in(
    transaction: ControlTransaction,
    credentials: (&AuditContext, Uuid),
    request: &CancelMemberRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT 1 FROM sqb_runs WHERE run_id=$1 AND kind='group'",
        vec![Parameter::Id(request.job_group_run_id)],
    )
    .await?;
    if rows.is_empty() {
        authorize_person(
            transaction,
            credentials,
            &PermissionScope::action(Action::RunCancel, None),
            DefaultRole::None,
        )
        .await?;
        return Err(ControlError::Invalid("group run was not found".into()));
    }
    let (transaction, group) = load_group(transaction, request.job_group_run_id).await?;
    let job = &request.job_key;
    let member = group
        .children
        .iter()
        .find(|child| child.request_json.job_key.as_ref() == Some(job));
    let (transaction, context) = authorize_execution(
        transaction,
        credentials,
        (
            member.map_or(&group.parent.request_json, |member| &member.request_json),
            Action::RunCancel,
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
        "SELECT r.run_id FROM recall_events e JOIN sqb_runs r ON e.invocation_id='scheduler/' || CAST(r.run_id AS TEXT) \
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
        return request_cancel(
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
    request_cancel(
        transaction,
        &context,
        (
            member.request_json.run_id,
            request.event_id,
            &request.reason,
        ),
        request.force,
    )
    .await
}

/// Publish `context`'s cancel of run `run_id` with its audit; a forced one only while the run is already being cancelled.
async fn request_cancel(
    transaction: ControlTransaction,
    context: &AuditContext,
    (run_id, event_id, reason): (Uuid, Uuid, &str),
    force: bool,
) -> Result<(ControlTransaction, bool), ControlError> {
    let actor: String = context.actor.clone();
    let reason: String = reason.to_owned();
    change_run_in(
        transaction,
        (
            RunAuthority::Operator(context),
            &RunChangeRequest {
                run_id,
                event_id,
                claim_id: None,
                change: if force {
                    RunChange::ForceCancelRequested { actor, reason }
                } else {
                    RunChange::CancelRequested { actor, reason }
                },
            },
        ),
        None,
    )
    .await
}
