//! Retry-safe facts, lifecycle projection and terminal claim release form one transaction.

use serde_json::json;

use crate::runs::_helpers::lifecycle::changes::{
    check_finish, check_launch_claim, validate_authority, validate_change, validate_retry,
};
use crate::runs::_helpers::lifecycle::publish_change::publish_change;
use crate::runs::models::{ChangingRun, RunAuthority, RunChange, RunChangeRequest};
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, LeaseStep, Parameter};

/// Use authenticated authority, terminal unclaimed cancellation and `origin` (else the lease's) for failure links, in one transaction.
pub(crate) async fn change_run_in(
    mut transaction: ControlTransaction,
    (authority, request): (RunAuthority<'_>, &RunChangeRequest),
    origin: Option<&str>,
) -> Result<(ControlTransaction, bool), ControlError> {
    validate_authority(authority, request)?;
    if let RunAuthority::Scheduler(lease) = authority {
        transaction = check_lease(
            transaction,
            lease,
            LeaseStep {
                name: "changing run",
                run_id: Some(request.run_id),
            },
        )
        .await?;
    }
    let body = json!({"change": request});
    let (transaction, previous) = query(
        transaction,
        "SELECT invocation_id, payload FROM recall_events WHERE event_id=$1 LIMIT 1",
        vec![Parameter::Text(request.event_id.to_string())],
    )
    .await?;
    if let Some(previous) = previous.first() {
        validate_retry(previous, request, &body)?;
        return Ok((transaction, false));
    }
    let lock = match transaction.store {
        dagnet_store::store::models::ControlStore::Postgres(_) => " FOR UPDATE",
        dagnet_store::store::models::ControlStore::Sqlite(_) => "",
    };
    let (mut transaction, rows) = query(
        transaction,
        &format!("SELECT r.status, r.cancel_requested_at, r.node_counts_json, r.worker_instance FROM sqb_runs r WHERE r.run_id=$1{lock}"),
        vec![Parameter::Id(request.run_id)],
    )
    .await?;
    let state: ChangingRun = decode_row(
        rows.into_iter()
            .next()
            .ok_or_else(|| ControlError::Invalid("run does not exist".into()))?,
    )?;
    if matches!(request.change, RunChange::LaunchFailed { .. }) {
        transaction = check_launch_claim(transaction, request).await?;
    } else {
        validate_change(&state, request)?;
        transaction = check_finish(transaction, request).await?;
    }
    if matches!(request.change, RunChange::ForceCancelRequested { .. }) {
        let group;
        (transaction, group) = query(
            transaction,
            "SELECT 1 FROM sqb_runs WHERE run_id=$1 AND kind='group'",
            vec![Parameter::Id(request.run_id)],
        )
        .await?;
        if !group.is_empty() {
            return Err(ControlError::Invalid(
                "a job group run has no worker to force; force the cancel of a member instead"
                    .into(),
            ));
        }
    }
    let origin = match authority {
        RunAuthority::Scheduler(lease) => lease.origin.as_deref().or(origin),
        _ => origin,
    };
    let mut transaction = publish_change(transaction, (request, &state), origin).await?;
    if let (
        RunAuthority::Operator(context),
        RunChange::CancelRequested { reason, .. } | RunChange::ForceCancelRequested { reason, .. },
    ) = (authority, &request.change)
    {
        let forced: bool = matches!(request.change, RunChange::ForceCancelRequested { .. });
        let mut rows;
        (transaction, rows) = query(
            transaction,
            "SELECT location_id, target, status, cancel_requested_at FROM sqb_runs WHERE run_id=$1",
            vec![Parameter::Id(request.run_id)],
        )
        .await?;
        let after = rows.remove(0);
        transaction = append_audit(
            transaction,
            context,
            (
                request.event_id,
                if forced {
                    "run.force_cancel_requested"
                } else {
                    "run.cancel_requested"
                },
            ),
            (
                json!({"location_id": after["location_id"], "target": after["target"], "run_id": request.run_id}),
                json!({"status": state.status, "cancel_requested_at": state.cancel_requested_at}),
                json!({"status": after["status"], "cancel_requested_at": after["cancel_requested_at"], "forced": forced, "reason": reason}),
            ),
        )
        .await?;
    }
    if let RunAuthority::Scheduler(lease) = authority {
        transaction = check_lease(
            transaction,
            lease,
            LeaseStep {
                name: "changing run",
                run_id: Some(request.run_id),
            },
        )
        .await?;
    }
    Ok((transaction, true))
}
