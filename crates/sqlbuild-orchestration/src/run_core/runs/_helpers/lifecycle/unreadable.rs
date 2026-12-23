//! Fail one run or group whose pinned snapshot or own stored record can't be read, with the normal failed status and events, so scheduling carries on for everything else.

use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::run_core::runs::_helpers::groups::lifecycle::group_change;
use crate::run_core::runs::_helpers::lifecycle::change_run::change_run_in;
use crate::run_core::runs::constants::MEMBER_CHANGES_PER_TURN;
use crate::run_core::runs::models::RunReasonCode;
use crate::run_core::runs::types::{ChangeRequestFields, RunChangeKind, RunHost};
use dagnet_control::scheduler::constants::RENEW_INTERVAL_SECONDS;
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{
    ControlStore, ControlTransaction, LeaseStep, Parameter, TransactionMode,
};

/// The run's failure, as the scheduler records it.
fn failed<H: RunHost>() -> H::Change {
    failed_with::<H>(
        H::UNREADABLE_SNAPSHOT.into(),
        RunReasonCode::SnapshotUnreadable,
    )
}

fn failed_with<H: RunHost>(reason: String, reason_code: RunReasonCode) -> H::Change {
    H::Change::run_ended(RunOutcome::Failed, reason, Some(reason_code))
}

/// End the queued run `run_id`, whose stored record no longer decodes, failed with `detail`, in the claim's transaction under the scheduler's lease. The caller logs it once that transaction commits.
pub(crate) async fn fail_unreadable_record<H: RunHost>(
    transaction: ControlTransaction,
    lease: &SchedulerLease,
    (run_id, detail): (Uuid, &str),
) -> Result<ControlTransaction, ControlError> {
    fail_queued::<H>(
        transaction,
        lease,
        (run_id, b"unreadable-run-record"),
        (
            format!("{}: {detail}", H::RUN_RECORD_UNREADABLE),
            RunReasonCode::RunRecordUnreadable,
        ),
    )
    .await
}

/// Under the savepoint `candidate_claim`, end the queued run `run_id` failed before launch when another SQLBuild release than the server's published its snapshot `snapshot_id`, rolling the savepoint back and releasing it; whether it did.
pub(crate) async fn fail_other_release<H: RunHost>(
    transaction: ControlTransaction,
    lease: &SchedulerLease,
    (run_id, snapshot_id): (Uuid, Uuid),
) -> Result<(ControlTransaction, bool), ControlError> {
    let (transaction, reason) = H::release_mismatch(transaction, snapshot_id).await?;
    let Some(reason) = reason else {
        return Ok((transaction, false));
    };
    let (transaction, _) =
        query(transaction, "ROLLBACK TO SAVEPOINT candidate_claim", vec![]).await?;
    let (transaction, _) = query(transaction, "RELEASE SAVEPOINT candidate_claim", vec![]).await?;
    let transaction = fail_queued::<H>(
        transaction,
        lease,
        (run_id, b"other-release-snapshot"),
        (reason, RunReasonCode::ReleaseMismatch),
    )
    .await?;
    Ok((transaction, true))
}

/// End the queued run `run_id` failed with `reason` and `code` under the scheduler's lease; `cause` names the change, so a retried claim records it once.
async fn fail_queued<H: RunHost>(
    transaction: ControlTransaction,
    lease: &SchedulerLease,
    (run_id, cause): (Uuid, &[u8]),
    (reason, code): (String, RunReasonCode),
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) = change_run_in::<H>(
        transaction,
        (
            RunAuthority::Scheduler(lease),
            &H::ChangeRequest::server_change(
                Uuid::new_v5(&run_id, cause),
                (run_id, None),
                failed_with::<H>(reason, code),
            ),
        ),
        None,
    )
    .await?;
    Ok(transaction)
}

/// Report a failed record only after the scheduler has committed the failure.
pub(crate) fn logged_unreadable_records(failed: Option<(Uuid, String)>) {
    if let Some((run_id, detail)) = failed {
        eprintln!(
            "run {run_id}: its stored record can't be read, so the scheduler failed it: {detail}"
        );
    }
}

/// End the unclaimed run `run_id` failed, in its own transaction under the scheduler's lease.
pub(crate) async fn fail_unreadable_run<H: RunHost>(
    store: &ControlStore,
    lease: &SchedulerLease,
    run_id: Uuid,
) -> Result<(), ControlError> {
    let transaction = check_lease(
        begin(store, TransactionMode::Write).await?,
        lease,
        LeaseStep {
            name: "failing the unreadable run",
            run_id: Some(run_id),
        },
    )
    .await?;
    let (transaction, _) = change_run_in::<H>(
        transaction,
        (
            RunAuthority::Scheduler(lease),
            &H::ChangeRequest::server_change(
                Uuid::new_v5(&run_id, b"unreadable-snapshot"),
                (run_id, None),
                failed::<H>(),
            ),
        ),
        None,
    )
    .await?;
    commit(
        check_lease(
            transaction,
            lease,
            LeaseStep {
                name: "failing the unreadable run",
                run_id: Some(run_id),
            },
        )
        .await?,
    )
    .await
}

/// Fail group `group_id`, whose snapshot can't be read, under the scheduler's lease, a page of members per writer turn so other writers go between turns. The group ends failed only once no member is open, so a member still running keeps its pool slots until it ends; a later pass, which meets the same unreadable snapshot, finishes the group.
pub(crate) async fn fail_unreadable_group<H: RunHost>(
    store: &ControlStore,
    lease: &SchedulerLease,
    group_id: Uuid,
) -> Result<(), ControlError> {
    let mut renewed = Instant::now();
    while fail_unreadable_group_page::<H>(store, lease, group_id).await? {
        if renewed.elapsed() >= Duration::from_secs(RENEW_INTERVAL_SECONDS) {
            renew_lease(store, lease).await?;
            renewed = Instant::now();
        }
    }
    Ok(())
}

/// In one transaction under the scheduler's lease, ask up to `MEMBER_CHANGES_PER_TURN` unfinished members of group `group_id` to cancel, and end the group failed once none is open; whether members are left for another turn. A scheduler that stops between turns meets the same unreadable snapshot on its next pass, before it claims a member, and carries on. A member that never launched ends cancelled before launch, a running one is asked to stop.
pub(crate) async fn fail_unreadable_group_page<H: RunHost>(
    store: &ControlStore,
    lease: &SchedulerLease,
    group_id: Uuid,
) -> Result<bool, ControlError> {
    let mut transaction = check_lease(
        begin(store, TransactionMode::Write).await?,
        lease,
        LeaseStep {
            name: "cancelling the unreadable job group run",
            run_id: Some(group_id),
        },
    )
    .await?;
    let members;
    (transaction, members) = query(
        transaction,
        "SELECT run_id FROM {prefix}runs WHERE parent_run_id=$1 AND cancel_requested_at IS NULL \
         AND status IN ('queued','launched','running','unresponsive') ORDER BY run_id LIMIT $2",
        vec![
            Parameter::Id(group_id),
            Parameter::Integer(MEMBER_CHANGES_PER_TURN as i64),
        ],
    )
    .await?;
    let more = !members.is_empty();
    for member in members {
        let member_id: Uuid = serde_json::from_value(member["run_id"].clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))?;
        transaction = group_change::<H>(
            transaction,
            (
                member_id,
                H::Change::cancel_requested("system:group".into(), H::UNREADABLE_SNAPSHOT.into()),
            ),
            lease.origin.as_deref(),
        )
        .await?;
    }
    if !more {
        let locking = if transaction.is_postgres() {
            " FOR NO KEY UPDATE SKIP LOCKED"
        } else {
            ""
        };
        let open;
        (transaction, open) = query(
            transaction,
            &format!("SELECT 1 AS open FROM {{prefix}}runs WHERE run_id=$1 AND status IN ('queued','launched','running','unresponsive') \
             AND NOT EXISTS (SELECT 1 FROM {{prefix}}runs m WHERE m.parent_run_id=$1 \
             AND m.status IN ('queued','launched','running','unresponsive')){locking}"),
            vec![Parameter::Id(group_id)],
        )
        .await?;
        if !open.is_empty() {
            transaction = group_change::<H>(
                transaction,
                (group_id, failed::<H>()),
                lease.origin.as_deref(),
            )
            .await?;
        }
    }
    commit(
        check_lease(
            transaction,
            lease,
            LeaseStep {
                name: "cancelling the unreadable job group run",
                run_id: Some(group_id),
            },
        )
        .await?,
    )
    .await?;
    Ok(more)
}
