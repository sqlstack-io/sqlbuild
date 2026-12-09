//! Fail one run or group whose pinned snapshot or own stored record can't be read, with the normal failed status and events, so scheduling carries on for everything else.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::runs::_helpers::groups::lifecycle::group_change;
use crate::runs::_helpers::lifecycle::change_run::change_run_in;
use crate::runs::models::{RunAuthority, RunChange, RunChangeRequest, RunOutcome, RunReasonCode};
use crate::scheduler::main::check_lease::check_lease;
use crate::scheduler::models::SchedulerLease;
use crate::store::constants::{RUN_RECORD_UNREADABLE, UNREADABLE_SNAPSHOT};
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit, decode_row::decode_row, query::query};
use crate::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};
use crate::store::types::Row;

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
    let (transaction, _) = change_run_in(
        transaction,
        (
            RunAuthority::Scheduler(lease),
            &RunChangeRequest {
                event_id: Uuid::new_v5(&run_id, b"unreadable-run-record"),
                run_id,
                claim_id: None,
                change: failed_with(
                    format!("{RUN_RECORD_UNREADABLE}: {detail}"),
                    RunReasonCode::RunRecordUnreadable,
                ),
            },
        ),
        None,
    )
    .await?;
    Ok(transaction)
}

/// End the queued run `run_id`, whose snapshot the SQLBuild release `published_by` published, failed before launch, in the claim's transaction under the scheduler's lease; the server runs `server`.
pub(crate) async fn fail_other_release(
    transaction: ControlTransaction,
    lease: &SchedulerLease,
    (run_id, published_by, server): (Uuid, &str, &str),
) -> Result<ControlTransaction, ControlError> {
    let reason: String = format!(
        "this run's snapshot was published by SQLBuild {published_by} and the server runs SQLBuild {server}; publish it again from a location that runs SQLBuild {server}"
    );
    eprintln!("run {run_id}: the scheduler failed it before launch: {reason}");
    let (transaction, _) = change_run_in(
        transaction,
        (
            RunAuthority::Scheduler(lease),
            &RunChangeRequest {
                event_id: Uuid::new_v5(&run_id, b"other-release-snapshot"),
                run_id,
                claim_id: None,
                change: failed_with(reason, RunReasonCode::ReleaseMismatch),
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
