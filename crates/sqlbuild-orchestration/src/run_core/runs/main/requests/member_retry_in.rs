//! `member_retry_in`: the member's next attempt, attempt N+1, which its dependents wait for, and the next attempts of the other members its failure blocked; it takes the place of a queued automatic retry and leaves the `[retry]` policy's count alone.

use crate::run_core::runs::_helpers::groups::lifecycle::group_change;
use crate::run_core::runs::_helpers::lifecycle::events::append_run_event;
use crate::run_core::runs::_helpers::requests::member_retry::{
    group_version, plan_retry, queue_resumed, retry_source,
};
use crate::run_core::runs::constants::{
    MEMBER_RETRY_AUDIT_TAG, MEMBER_RETRY_OPERATION, MEMBER_RETRY_PLANS, MEMBER_RETRYING_EVENT,
};
use crate::run_core::runs::main::groups::load_group::load_group;
use crate::run_core::runs::models::{RetryMemberRequest, RunAction};
use crate::run_core::runs::types::{RunChangeKind, RunHost, RunRequestFields};
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::groups::models::RetrySource;
use dagnet_server::runs::constants::RETRY_ACTOR;
use dagnet_server::runs::main::history::record_authored::record_authored;
use dagnet_server::runs::main::history::refuse_derived_run_id::refuse_derived_run_id;
use dagnet_server::runs::main::history::request_retry::request_retry;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, ControlTransaction, TransactionMode};
use serde_json::json;
use uuid::Uuid;

/// The member's next attempt, attempt N+1, which its dependents wait for, and the next attempts of the other members its failure blocked; it takes the place of a queued automatic retry and leaves the `[retry]` policy's count alone. Whether it was new.
pub(crate) async fn member_retry_in<H: RunHost>(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    request: &RetryMemberRequest,
) -> Result<(ControlTransaction, bool), ControlError> {
    refuse_derived_run_id(request.run_id)?;
    let mut plans = 0;
    let (transaction, group, plan) = loop {
        plans += 1;
        let read = begin(store, TransactionMode::Read).await?;
        let (read, before) =
            group_version(read, (request.job_group_run_id, &request.job_key)).await?;
        let prepared = if !before.is_empty() {
            let (read, group) = load_group::<H>(read, request.job_group_run_id).await?;
            let plan = plan_retry(read, &group, request).await;
            Some((group, plan))
        } else {
            commit(read).await?;
            None
        };
        let transaction = begin(store, TransactionMode::Write).await?;
        if let Some(writer) = transaction.writer() {
            writer
                .step
                .get_or_init(|| dagnet_store::store::models::LeaseStep {
                    name: MEMBER_RETRY_OPERATION,
                    run_id: Some(request.run_id),
                });
            writer.group.get_or_init(|| request.job_group_run_id);
            writer.principal.get_or_init(|| credentials);
        }
        let (transaction, current) =
            group_version(transaction, (request.job_group_run_id, &request.job_key)).await?;
        if current != before {
            if let Some((group, _)) = prepared
                && group.children.iter().any(|child| {
                    child.request_json.run_id() == request.run_id
                        && child.request_json.job_key() == Some(request.job_key.as_str())
                })
                && before
                    .iter()
                    .map(|row| &row["run_id"])
                    .eq(current.iter().map(|row| &row["run_id"]))
            {
                break (transaction, group, Err(ControlError::GroupChanged));
            }
            if plans >= MEMBER_RETRY_PLANS {
                return Err(ControlError::GroupChanged);
            }
            continue;
        }
        let Some((group, plan)) = prepared else {
            H::authorize_action(transaction, (context, credentials), RunAction::Rerun).await?;
            return Err(ControlError::Invalid("group run was not found".into()));
        };
        break (transaction, group, plan);
    };
    let job = &request.job_key;
    let member = group
        .children
        .iter()
        .find(|child| child.request_json.job_key() == Some(job));
    let (transaction, authorized) = H::authorize_run(
        transaction,
        (context, credentials),
        (
            member.map_or(&group.parent.request_json, |member| &member.request_json),
            RunAction::Rerun,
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
    let (member, source) = retry_source(&group, job)?;
    let latest = &member.request_json;
    let transaction = if source == RetrySource::Stop {
        H::authorize_run(
            transaction,
            (context, credentials),
            (latest, RunAction::Cancel),
        )
        .await?
        .0
    } else {
        transaction
    };
    let (mut frozen, mut resumed) = plan?;
    frozen.set_requested_by(authorized.actor.clone());
    for next in &mut resumed {
        next.set_requested_by(authorized.actor.clone());
    }
    let (transaction, context) = H::authorize_run(
        transaction,
        (context, credentials),
        (&frozen, RunAction::Rerun),
    )
    .await?;
    let transaction = H::authorize_runs(
        transaction,
        (&context, credentials),
        (&resumed, RunAction::Rerun),
    )
    .await?;
    let mut transaction = H::queue_run(transaction, &frozen).await?;
    if source != RetrySource::Ended {
        let actor = if source == RetrySource::Replace {
            RETRY_ACTOR.into()
        } else {
            context.actor.clone()
        };
        transaction = group_change::<H>(
            transaction,
            (
                latest.run_id(),
                H::Change::cancel_requested(actor, format!("replaced by retry {}", request.run_id)),
            ),
            None,
        )
        .await?;
    }
    let transaction = queue_resumed(transaction, (&group, &frozen), &resumed).await?;
    let (transaction, _) = append_run_event::<H>(
        transaction,
        (
            request.job_group_run_id,
            Uuid::new_v5(&request.run_id, MEMBER_RETRYING_EVENT.as_bytes()),
        ),
        MEMBER_RETRYING_EVENT,
        json!({
            "resource_kind": "job",
            "resource_name": job,
            "member": {
                "job_key": job,
                "run_id": latest.run_id(),
                "retry_run_id": request.run_id,
                "attempt": frozen.member_attempt(),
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
            json!({"location_id": frozen.location_id(), "target": frozen.target(), "job_key": job, "run_id": request.run_id}),
            json!({"group_run_id": request.job_group_run_id, "source_run_id": latest.run_id()}),
            json!({"request": request, "frozen": frozen, "resumed": resumed.iter().map(|next| next.run_id()).collect::<Vec<_>>()}),
        ),
    )
    .await?;
    Ok((transaction, true))
}
