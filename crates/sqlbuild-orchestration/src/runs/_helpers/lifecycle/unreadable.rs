//! Fail one run or group whose pinned snapshot can't be read, with the normal failed status and events, so scheduling carries on for everything else.

use uuid::Uuid;

use crate::runs::_helpers::groups::lifecycle::group_change;
use crate::runs::_helpers::lifecycle::change_run::change_run_in;
use crate::runs::models::{RunAuthority, RunChange, RunChangeRequest, RunOutcome, RunReasonCode};
use crate::scheduler::main::check_lease::check_lease;
use crate::scheduler::models::SchedulerLease;
use crate::store::constants::UNREADABLE_SNAPSHOT;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit, query::query};
use crate::store::models::{ControlStore, Parameter, TransactionMode};

/// The run's failure, as the scheduler records it.
fn failed() -> RunChange {
    RunChange::Finished {
        outcome: RunOutcome::Failed,
        reason: UNREADABLE_SNAPSHOT.into(),
        reason_code: Some(RunReasonCode::SnapshotUnreadable),
        exit_code: None,
    }
}

/// End the unclaimed run `run_id` failed, in its own transaction under the scheduler's lease.
pub(crate) async fn fail_unreadable_run(
    store: &ControlStore,
    lease: &SchedulerLease,
    run_id: Uuid,
) -> Result<(), ControlError> {
    let transaction = check_lease(begin(store, TransactionMode::Write).await?, lease).await?;
    let (transaction, _) = change_run_in(
        transaction,
        (
            RunAuthority::Scheduler(lease),
            &RunChangeRequest {
                event_id: Uuid::new_v5(&run_id, b"unreadable-snapshot"),
                run_id,
                claim_id: None,
                change: failed(),
            },
        ),
        None,
    )
    .await?;
    commit(check_lease(transaction, lease).await?).await
}

/// Ask each unfinished member of group `group_id` to cancel, in one transaction under the scheduler's lease: one that never launched ends cancelled before launch, a running one is asked to stop. The group ends failed only once no member is open, so a member still running keeps its pool slots until it ends; a later pass, which meets the same unreadable snapshot, finishes the group.
pub(crate) async fn fail_unreadable_group(
    store: &ControlStore,
    lease: &SchedulerLease,
    group_id: Uuid,
) -> Result<(), ControlError> {
    let mut transaction = check_lease(begin(store, TransactionMode::Write).await?, lease).await?;
    let members;
    (transaction, members) = query(
        transaction,
        "SELECT run_id FROM sqb_runs WHERE parent_run_id=$1 AND cancel_requested_at IS NULL \
         AND status IN ('queued','launched','running','unresponsive') ORDER BY run_id",
        vec![Parameter::Id(group_id)],
    )
    .await?;
    for member in members {
        let member_id: Uuid = serde_json::from_value(member["run_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        transaction = group_change(
            transaction,
            (
                member_id,
                RunChange::CancelRequested {
                    actor: "system:group".into(),
                    reason: UNREADABLE_SNAPSHOT.into(),
                },
            ),
            lease.origin.as_deref(),
        )
        .await?;
    }
    let open;
    (transaction, open) = query(
        transaction,
        "SELECT 1 AS open FROM sqb_runs WHERE run_id=$1 AND status IN ('queued','launched','running','unresponsive') \
         AND NOT EXISTS (SELECT 1 FROM sqb_runs m WHERE m.parent_run_id=$1 \
         AND m.status IN ('queued','launched','running','unresponsive'))",
        vec![Parameter::Id(group_id)],
    )
    .await?;
    if !open.is_empty() {
        transaction =
            group_change(transaction, (group_id, failed()), lease.origin.as_deref()).await?;
    }
    commit(check_lease(transaction, lease).await?).await
}
