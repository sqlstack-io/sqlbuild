//! Fail one run or group whose pinned snapshot or own stored record can't be read, with the normal failed status and events, so scheduling carries on for everything else.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::releases::main::release_version::release_version;
use crate::runs::_helpers::groups::lifecycle::group_change;
use crate::runs::_helpers::lifecycle::change_run::change_run_in;
use crate::runs::constants::MEMBER_CHANGES_PER_TURN;
use crate::runs::models::{RunAuthority, RunChange, RunChangeRequest, RunOutcome, RunReasonCode};
use crate::snapshots::constants::{RUN_RECORD_UNREADABLE, UNREADABLE_SNAPSHOT};
use dagnet_control::scheduler::constants::RENEW_INTERVAL_SECONDS;
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{
    ControlStore, ControlTransaction, LeaseStep, Parameter, TransactionMode,
};
use dagnet_store::store::types::Row;

/// Stored rows already logged as unaddressable, by their raw run ID, so each is logged once per process.
static UNADDRESSABLE_LOGGED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// The run's failure, as the scheduler records it.
fn failed() -> RunChange {
    failed_with(
        UNREADABLE_SNAPSHOT.into(),
        RunReasonCode::SnapshotUnreadable,
    )
}

fn failed_with(reason: String, reason_code: RunReasonCode) -> RunChange {
    RunChange::Finished {
        outcome: RunOutcome::Failed,
        reason,
        reason_code: Some(reason_code),
        exit_code: None,
        help: None,
    }
}

/// What a row that doesn't decode says went wrong, for its marker or failure reason.
pub(crate) fn decode_failure(error: ControlError) -> String {
    match error {
        ControlError::Invalid(message) => message,
        other => other.to_string(),
    }
}

/// The run a row that doesn't decode belongs to, read from its `run_id` alone; none, logged once, when even that can't be read, so the caller skips the row rather than stop. Such a row stays queued; only a hand-edited SQLite store can hold one, and a page of 100 of them in a row ends a claim pass early.
pub(crate) fn unreadable_run_id(row: &Row, detail: &str) -> Option<Uuid> {
    let raw = row.get("run_id").cloned().unwrap_or_default();
    if let Ok(run_id) = serde_json::from_value::<Uuid>(raw.clone()) {
        return Some(run_id);
    }
    let raw = raw.to_string();
    if UNADDRESSABLE_LOGGED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(raw.clone())
    {
        eprintln!(
            "a queued run row with run ID {raw} can't be read or addressed, so the scheduler skips it: {detail}"
        );
    }
    None
}

/// End the queued run `run_id`, whose stored record no longer decodes, failed with `detail`, in the claim's transaction under the scheduler's lease. The caller logs it with `logged_unreadable_records` once that transaction commits.
pub(crate) async fn fail_unreadable_record(
    transaction: ControlTransaction,
    lease: &SchedulerLease,
    (run_id, detail): (Uuid, &str),
) -> Result<ControlTransaction, ControlError> {
    fail_queued(
        transaction,
        lease,
        (run_id, b"unreadable-run-record"),
        (
            format!("{RUN_RECORD_UNREADABLE}: {detail}"),
            RunReasonCode::RunRecordUnreadable,
        ),
    )
    .await
}

/// Under the savepoint `candidate_claim`, end the queued run `run_id` failed before launch when another SQLBuild release than the server's published its snapshot `snapshot_id`, rolling the savepoint back and releasing it; whether it did.
pub(crate) async fn fail_other_release(
    transaction: ControlTransaction,
    lease: &SchedulerLease,
    (run_id, snapshot_id): (Uuid, Uuid),
) -> Result<(ControlTransaction, bool), ControlError> {
    let Some(server) = release_version() else {
        return Ok((transaction, false));
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT sqb_version FROM sqb_snapshots WHERE snapshot_id=$1",
        vec![Parameter::Id(snapshot_id)],
    )
    .await?;
    let published_by: Option<&str> = rows
        .first()
        .and_then(|row| row.get("sqb_version"))
        .and_then(serde_json::Value::as_str);
    let Some(published_by) = published_by.filter(|published_by| *published_by != server) else {
        return Ok((transaction, false));
    };
    let reason: String = format!(
        "this run's snapshot was published by SQLBuild {published_by} and the server runs SQLBuild {server}; publish it again from a location that runs SQLBuild {server}"
    );
    let (transaction, _) =
        query(transaction, "ROLLBACK TO SAVEPOINT candidate_claim", vec![]).await?;
    let (transaction, _) = query(transaction, "RELEASE SAVEPOINT candidate_claim", vec![]).await?;
    let transaction = fail_queued(
        transaction,
        lease,
        (run_id, b"other-release-snapshot"),
        (reason, RunReasonCode::ReleaseMismatch),
    )
    .await?;
    Ok((transaction, true))
}

/// End the queued run `run_id` failed with `reason` and `code` under the scheduler's lease; `cause` names the change, so a retried claim records it once.
async fn fail_queued(
    transaction: ControlTransaction,
    lease: &SchedulerLease,
    (run_id, cause): (Uuid, &[u8]),
    (reason, code): (String, RunReasonCode),
) -> Result<ControlTransaction, ControlError> {
    let (transaction, _) = change_run_in(
        transaction,
        (
            RunAuthority::Scheduler(lease),
            &RunChangeRequest {
                event_id: Uuid::new_v5(&run_id, cause),
                run_id,
                claim_id: None,
                change: failed_with(reason, code),
            },
        ),
        None,
    )
    .await?;
    Ok(transaction)
}

/// `value`, after logging each run `fail_unreadable_record` failed in the transaction that produced it, which has committed; a failed run is never claimed again, so each is logged once.
pub(crate) fn logged_unreadable_records<T>((value, failed): (T, Vec<(Uuid, String)>)) -> T {
    for (run_id, detail) in failed {
        eprintln!(
            "run {run_id}: its stored record can't be read, so the scheduler failed it: {detail}"
        );
    }
    value
}

/// The rows that decode as `T`. A row that doesn't is left out, for its listing to name and claiming to fail; any other failure is returned.
pub(crate) fn readable_rows<T: DeserializeOwned>(rows: Vec<Row>) -> Result<Vec<T>, ControlError> {
    let mut readable: Vec<T> = Vec::with_capacity(rows.len());
    for row in rows {
        match decode_row(row) {
            Ok(value) => readable.push(value),
            Err(ControlError::Invalid(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(readable)
}

/// End the unclaimed run `run_id` failed, in its own transaction under the scheduler's lease.
pub(crate) async fn fail_unreadable_run(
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
pub(crate) async fn fail_unreadable_group(
    store: &ControlStore,
    lease: &SchedulerLease,
    group_id: Uuid,
) -> Result<(), ControlError> {
    let mut renewed = Instant::now();
    while fail_unreadable_group_page(store, lease, group_id).await? {
        if renewed.elapsed() >= Duration::from_secs(RENEW_INTERVAL_SECONDS) {
            renew_lease(store, lease).await?;
            renewed = Instant::now();
        }
    }
    Ok(())
}

/// In one transaction under the scheduler's lease, ask up to `MEMBER_CHANGES_PER_TURN` unfinished members of group `group_id` to cancel, and end the group failed once none is open; whether members are left for another turn. A scheduler that stops between turns meets the same unreadable snapshot on its next pass, before it claims a member, and carries on. A member that never launched ends cancelled before launch, a running one is asked to stop.
pub(crate) async fn fail_unreadable_group_page(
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
        "SELECT run_id FROM sqb_runs WHERE parent_run_id=$1 AND cancel_requested_at IS NULL \
         AND status IN ('queued','launched','running','unresponsive') ORDER BY run_id LIMIT $2",
        vec![
            Parameter::Id(group_id),
            Parameter::Integer(MEMBER_CHANGES_PER_TURN as i64 + 1),
        ],
    )
    .await?;
    let more = members.len() > MEMBER_CHANGES_PER_TURN;
    for member in members.into_iter().take(MEMBER_CHANGES_PER_TURN) {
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
    if !more {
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
