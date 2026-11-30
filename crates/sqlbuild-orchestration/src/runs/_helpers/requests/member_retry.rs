//! A person's retry of a member job inside its group run, which is still going, published with its audit atomically.

use std::collections::BTreeSet;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::main::decisions::authorize_person::authorize_person;
use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::runs::_helpers::groups::context::load_group;
use crate::runs::_helpers::groups::lifecycle::group_change;
use crate::runs::_helpers::lifecycle::events::append_run_event;
use crate::runs::_helpers::lifecycle::retries::member_unfinished;
use crate::runs::_helpers::requests::permissions::authorize_execution;
use crate::runs::_helpers::requests::publication::{record_authored, request_retry};
use crate::runs::_helpers::requests::rerun::rerun_write_set;
use crate::runs::_helpers::requests::run_id::refuse_derived_run_id;
use crate::runs::constants::{
    MEMBER_RETRY_AUDIT_TAG, MEMBER_RETRYING_EVENT, RETRY_ACTOR, SKIPPED_RUN_NODE_STATUS,
};
use crate::runs::main::requests::queue_run::queue_run;
use crate::runs::models::{
    GroupContext, GroupRun, RetryMemberRequest, RetryMemberScope, RunChange, RunOrigin, RunRequest,
    RunStatus,
};
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlTransaction, Parameter};

/// The member's next attempt, attempt N+1, which its dependents wait for, and the next attempts of the ended members its failure blocked; it takes the place of a queued automatic retry and leaves the `[retry]` policy's count alone. Whether it was new.
pub(crate) async fn member_retry_in(
    transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Uuid),
    request: &RetryMemberRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    refuse_derived_run_id(request.run_id)?;
    let (transaction, rows) = query(
        transaction,
        "SELECT 1 FROM sqb_runs WHERE run_id=$1 AND kind='group'",
        vec![Parameter::Id(request.group_run_id)],
    )
    .await?;
    if rows.is_empty() {
        authorize_person(
            transaction,
            (context, credentials),
            &PermissionScope::action(Action::RunRerun, None),
            DefaultRole::None,
        )
        .await?;
        return Err(ControlError::Invalid("group run was not found".into()));
    }
    let (transaction, group) = load_group(transaction, request.group_run_id).await?;
    let job = &request.job_key;
    let member = group
        .children
        .iter()
        .find(|child| child.request_json.job_key.as_ref() == Some(job));
    let (transaction, authorized) = authorize_execution(
        transaction,
        (context, credentials),
        (
            member.map_or(&group.parent.request_json, |member| &member.request_json),
            Action::RunRerun,
        ),
    )
    .await?;
    if request.reason.trim().is_empty() {
        return Err(ControlError::Invalid("member retry needs a reason".into()));
    }
    let (transaction, replayed) =
        request_retry(transaction, &authorized, (request.run_id, &json!(request))).await?;
    if replayed {
        return Ok((transaction, false));
    }
    if group.parent.state.status.is_terminal()
        || group.parent.state.cancel_requested_at.is_some()
        || group.stopped()
    {
        return Err(ControlError::Invalid(
            "group run has ended; start a new run instead".into(),
        ));
    }
    let Some(member) = member else {
        return Err(ControlError::Invalid(format!(
            "{job} is not a member of this group run"
        )));
    };
    let latest = &member.request_json;
    let replaced = queued_retry(member);
    if !member.state.status.is_terminal() && !replaced {
        return Err(ControlError::Invalid(format!(
            "{job} is still queued or running"
        )));
    }
    let (transaction, (selection, write_set)) =
        retried_nodes(transaction, (request, latest, replaced)).await?;
    let attempt = if replaced {
        latest.member_attempt.unwrap_or(2)
    } else {
        latest.member_attempt.unwrap_or(1).saturating_add(1)
    };
    let frozen = RunRequest {
        run_id: request.run_id,
        origin: RunOrigin::Rerun,
        rerun_of_run_id: Some(latest.run_id),
        chain_run_id: Some(latest.chain_run_id.unwrap_or(latest.run_id)),
        requested_by: authorized.actor.clone(),
        selection,
        write_set,
        retry: None,
        member_attempt: Some(attempt),
        ..latest.clone()
    };
    let (transaction, context) = authorize_execution(
        transaction,
        (context, credentials),
        (&frozen, Action::RunRerun),
    )
    .await?;
    let (transaction, resumed) =
        resumed_attempts(transaction, (&context, credentials), (&group, &frozen)).await?;
    let mut transaction = queue_run(transaction, &frozen).await?;
    if replaced {
        transaction = group_change(
            transaction,
            (
                latest.run_id,
                RunChange::CancelRequested {
                    actor: RETRY_ACTOR.into(),
                    reason: format!("replaced by retry {}", request.run_id),
                },
            ),
            None,
        )
        .await?;
    }
    let transaction = queue_resumed(transaction, (&group, &frozen), &resumed).await?;
    let (transaction, _) = append_run_event(
        transaction,
        (
            request.group_run_id,
            Uuid::new_v5(&request.run_id, MEMBER_RETRYING_EVENT.as_bytes()),
        ),
        MEMBER_RETRYING_EVENT,
        json!({
            "resource_kind": "job",
            "resource_name": job,
            "member": {
                "job_key": job,
                "run_id": latest.run_id,
                "retry_run_id": request.run_id,
                "attempt": attempt,
                "requested_by": context.actor,
                "scope": request.scope,
            }
        }),
    )
    .await?;
    let transaction =
        record_authored(transaction, &context, (request.run_id, &json!(request))).await?;
    let transaction = append_audit(
        transaction,
        &context,
        (
            Uuid::new_v5(&request.run_id, MEMBER_RETRY_AUDIT_TAG),
            "run.member_retry_requested",
        ),
        (
            json!({"location_id": frozen.location_id, "target": frozen.target, "job_key": job, "run_id": request.run_id}),
            json!({"group_run_id": request.group_run_id, "source_run_id": latest.run_id}),
            json!({"request": request, "frozen": frozen, "resumed": resumed.iter().map(|(next, _)| next.run_id).collect::<Vec<_>>()}),
        ),
    )
    .await?;
    Ok((transaction, true))
}

/// The next attempt of each other ended member, of the nodes it skipped because of a node `retry` builds again. Each waits for `retry` as the member's dependents do, and ends skipped again, naming the cause, if `retry` fails. A member with unfinished nodes of its own is left for its own retry, which still finds them. Each attempt with the actor it was authorized as, in member order; nothing is written, so a denial, which commits its audit, leaves no attempt behind.
async fn resumed_attempts(
    mut transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Uuid),
    (group, retry): (&GroupContext, &RunRequest),
) -> Result<(ControlTransaction, Vec<(RunRequest, String)>), ControlError> {
    let mut resumed: Vec<(RunRequest, String)> = Vec::new();
    for member in &group.children {
        let latest = &member.request_json;
        let Some(job) = latest.job_key.as_ref() else {
            continue;
        };
        if latest.job_key == retry.job_key || !member.state.status.is_terminal() {
            continue;
        }
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT node_key, skipped_because_of FROM sqb_run_nodes WHERE run_id=$1 AND kind='node' AND status=$2",
            vec![
                Parameter::Id(latest.run_id),
                Parameter::Text(SKIPPED_RUN_NODE_STATUS.into()),
            ],
        )
        .await?;
        let selection: BTreeSet<String> = rows
            .iter()
            .filter(|row| {
                row["skipped_because_of"]
                    .as_str()
                    .is_some_and(|cause| retry.selection.contains(cause))
            })
            .filter_map(|row| row["node_key"].as_str().map(str::to_owned))
            .collect();
        let own;
        (transaction, own) = member_unfinished(transaction, latest).await?;
        if selection.is_empty() || !own.is_empty() {
            continue;
        }
        let write_set;
        (transaction, write_set) = rerun_write_set(transaction, latest, &selection).await?;
        let attempt = latest.member_attempt.unwrap_or(1).saturating_add(1);
        let next = RunRequest {
            run_id: Uuid::new_v5(&retry.run_id, format!("resume/{job}").as_bytes()),
            origin: RunOrigin::Rerun,
            rerun_of_run_id: Some(latest.run_id),
            chain_run_id: Some(latest.chain_run_id.unwrap_or(latest.run_id)),
            requested_by: retry.requested_by.clone(),
            selection,
            write_set,
            retry: None,
            member_attempt: Some(attempt),
            ..latest.clone()
        };
        let authorized;
        (transaction, authorized) = authorize_execution(
            transaction,
            (context, credentials),
            (&next, Action::RunRerun),
        )
        .await?;
        resumed.push((next, authorized.actor));
    }
    Ok((transaction, resumed))
}

/// Queue the attempts `resumed_attempts` authorized, each with its group run event.
async fn queue_resumed(
    mut transaction: ControlTransaction,
    (group, retry): (&GroupContext, &RunRequest),
    resumed: &[(RunRequest, String)],
) -> Result<ControlTransaction, ControlError> {
    for (next, actor) in resumed {
        let job = next.job_key.clone().unwrap_or_default();
        let latest = next.rerun_of_run_id;
        let attempt = next.member_attempt;
        transaction = queue_run(transaction, next).await?;
        (transaction, _) = append_run_event(
            transaction,
            (
                group.parent.request_json.run_id,
                Uuid::new_v5(&next.run_id, MEMBER_RETRYING_EVENT.as_bytes()),
            ),
            MEMBER_RETRYING_EVENT,
            json!({
                "resource_kind": "job",
                "resource_name": job,
                "member": {
                    "job_key": job,
                    "run_id": latest,
                    "retry_run_id": next.run_id,
                    "attempt": attempt,
                    "requested_by": actor,
                    "resumes_after": retry.job_key,
                    "nodes": next.selection,
                }
            }),
        )
        .await?;
    }
    Ok(transaction)
}

/// Whether the member's latest attempt is an automatic retry no worker has claimed, which a person's retry replaces.
fn queued_retry(member: &GroupRun) -> bool {
    member.state.status == RunStatus::Queued
        && member.state.worker_instance.is_none()
        && member.state.cancel_requested_at.is_none()
        && member.request_json.requested_by == RETRY_ACTOR
}

/// The nodes the retry builds and what it writes: the unfinished nodes of the member's latest attempt, which a replaced retry already selects, or every node of its first attempt.
async fn retried_nodes(
    transaction: ControlTransaction,
    (request, latest, replaced): (&RetryMemberRequest, &RunRequest, bool),
) -> Result<(ControlTransaction, (BTreeSet<String>, BTreeSet<String>)), ControlError> {
    let (transaction, source) = match request.scope {
        RetryMemberScope::UnfinishedNodes => (transaction, latest.clone()),
        RetryMemberScope::WholeJob => {
            let (transaction, rows) = query(
                transaction,
                "SELECT request_json FROM sqb_runs WHERE run_id=$1 AND parent_run_id=$2",
                vec![
                    Parameter::Id(Uuid::new_v5(
                        &request.group_run_id,
                        request.job_key.as_bytes(),
                    )),
                    Parameter::Id(request.group_run_id),
                ],
            )
            .await?;
            let first = rows.into_iter().next().ok_or_else(|| {
                ControlError::Invalid(format!(
                    "{} has no first attempt in this group run",
                    request.job_key
                ))
            })?;
            let first: RunRequest = serde_json::from_value(first["request_json"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            (transaction, first)
        }
    };
    let (transaction, selection) = match request.scope {
        RetryMemberScope::WholeJob => (transaction, source.selection.clone()),
        RetryMemberScope::UnfinishedNodes if replaced => (transaction, latest.selection.clone()),
        RetryMemberScope::UnfinishedNodes => member_unfinished(transaction, latest).await?,
    };
    if selection.is_empty() {
        return Err(ControlError::Invalid(format!(
            "{} has no unfinished nodes; retry the whole job instead",
            request.job_key
        )));
    }
    let (transaction, write_set) = rerun_write_set(transaction, &source, &selection).await?;
    Ok((transaction, (selection, write_set)))
}
