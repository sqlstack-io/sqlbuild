//! Retry-safe facts, lifecycle projection and terminal claim release form one transaction.

use serde_json::json;

use crate::runs::_helpers::transitions::locked_run;
use crate::runs::_helpers::transitions::{check_launch_claim, validate_change, validate_retry};
use crate::runs::models::{ChangingRun, RunAuthority, RunEvent, Transition};
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, LeaseStep, Parameter};

/// Use authenticated authority, terminal unclaimed cancellation and `origin` (else the lease's) for failure links, in one transaction.
pub async fn apply_event(
    mut transaction: ControlTransaction,
    (authority, origin): (RunAuthority<'_>, Option<&str>),
    (request, payload): (&RunEvent<'_>, &impl serde::Serialize),
    (check_finish, publish): (
        impl AsyncFnOnce(ControlTransaction) -> Result<ControlTransaction, ControlError>,
        impl AsyncFnOnce(
            ControlTransaction,
            &ChangingRun,
            Option<&str>,
        ) -> Result<ControlTransaction, ControlError>,
    ),
) -> Result<(ControlTransaction, bool), ControlError> {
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
    let body = json!({"change": payload});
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
    let (mut transaction, state) = locked_run(transaction, request.run_id).await?;
    if matches!(request.transition, Transition::LaunchFailed) {
        transaction = check_launch_claim(transaction, request).await?;
    } else {
        validate_change(&state, request)?;
        transaction = check_finish(transaction).await?;
    }
    if matches!(request.transition, Transition::Cancel { forced: true, .. }) {
        let group;
        (transaction, group) = query(
            transaction,
            "SELECT 1 FROM {prefix}runs WHERE run_id=$1 AND kind='group'",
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
    let mut transaction = publish(transaction, &state, origin).await?;
    transaction = audit_cancellation(transaction, authority, request, &state).await?;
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
async fn audit_cancellation(
    mut transaction: ControlTransaction,
    authority: RunAuthority<'_>,
    request: &RunEvent<'_>,
    state: &ChangingRun,
) -> Result<ControlTransaction, ControlError> {
    if let (RunAuthority::Operator(context), Transition::Cancel { forced, reason }) =
        (authority, request.transition)
    {
        let mut rows;
        (transaction, rows) = query(
            transaction,
            "SELECT location_id, target, status, cancel_requested_at FROM {prefix}runs WHERE run_id=$1",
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
    Ok(transaction)
}
