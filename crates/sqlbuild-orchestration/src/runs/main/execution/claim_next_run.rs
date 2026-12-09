//! Claim priority-ordered work without allowing a blocked page to starve later candidates.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use uuid::Uuid;

use crate::runs::_helpers::groups::admission::{
    admission_limits, earlier_waiter_blocks, limit_waiters,
};
use crate::runs::_helpers::groups::selection::child_ready;
use crate::runs::_helpers::groups::versions::member_on_newest;
use crate::runs::_helpers::lifecycle::claims::{publish_claim, readable_page, reserve_claims};
use crate::runs::_helpers::lifecycle::unreadable::{
    fail_other_release, fail_unreadable_run, logged_unreadable_records,
};
use crate::runs::models::{QueueCandidate, RunClaim, RunDispatch, RunRequest};
use crate::scheduler::main::check_lease::check_lease;
use crate::scheduler::models::SchedulerLease;
use crate::store::_helpers::release_version::release_version;
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{
    Connection, ControlStore, ControlTransaction, Parameter, TransactionMode,
};

/// Limits come from one installation configuration, never from competing per-job declarations. A run whose snapshot another SQLBuild release published fails before launch. A queued run whose own stored record doesn't decode fails with its decode error in the claim's transaction, and the claim moves on past it. A group member whose readiness needs its group's snapshot, and that snapshot can't be read, fails on its own and the claim moves on; a plain run reads no snapshot here. A run frozen again from a newer version gets a new node set, which a run page holding an older version reads whole.
pub async fn claim_next_run<'a>(
    store: &ControlStore,
    lease: &SchedulerLease,
    limits: &BTreeMap<String, NonZeroU32>,
    dispatch: impl Into<RunDispatch<'a>>,
) -> Result<Option<RunClaim>, ControlError> {
    let dispatch: RunDispatch<'a> = dispatch.into();
    loop {
        match claim_once(store, lease, limits, dispatch).await {
            Err(ControlError::UnreadableSnapshot {
                run_id: Some(run_id),
                ..
            }) => fail_unreadable_run(store, lease, run_id).await?,
            claimed => return claimed.map(logged_unreadable_records),
        }
    }
}

async fn claim_once(
    store: &ControlStore,
    lease: &SchedulerLease,
    limits: &BTreeMap<String, NonZeroU32>,
    dispatch: RunDispatch<'_>,
) -> Result<(Option<RunClaim>, Vec<(Uuid, String)>), ControlError> {
    let (mut transaction, waiters) = limit_waiters(
        check_lease(begin(store, TransactionMode::Write).await?, lease).await?,
        dispatch.eligible,
    )
    .await?;
    let locking = if matches!(transaction.connection, Some(Connection::Postgres(_))) {
        " FOR UPDATE OF r SKIP LOCKED"
    } else {
        ""
    };
    let mut after: Option<QueueCandidate> = None;
    let mut failed: Vec<(Uuid, String)> = Vec::new();
    loop {
        let page: Vec<(QueueCandidate, Option<String>)>;
        (transaction, (page, failed)) = readable_page(
            transaction,
            (lease, (after.as_ref(), dispatch, locking)),
            failed,
        )
        .await?;
        if page.is_empty() {
            commit(check_lease(transaction, lease).await?).await?;
            return Ok((None, failed));
        }
        for (candidate, file) in page {
            let file: Option<&str> = file.as_deref();
            if !candidate.request_json.due(transaction.now) {
                after = Some(candidate);
                continue;
            }
            let run_id = candidate.request_json.run_id;
            let ready;
            (transaction, ready) = child_ready(transaction, &candidate.request_json)
                .await
                .map_err(|error| error.for_run(run_id))?;
            if !ready {
                after = Some(candidate);
                continue;
            }
            let wanted = admission_limits(&candidate.request_json, [], file);
            if earlier_waiter_blocks(&waiters, &candidate, &wanted) {
                after = Some(candidate);
                continue;
            }
            let starting;
            (transaction, starting) =
                reserved_start(transaction, &candidate.request_json, (limits, file)).await?;
            let Some(starting) = starting else {
                after = Some(candidate);
                continue;
            };
            let published_by;
            (transaction, published_by) = other_release(transaction, starting.snapshot_id).await?;
            if let Some((published_by, server)) = published_by {
                (transaction, _) =
                    query(transaction, "ROLLBACK TO SAVEPOINT candidate_claim", vec![]).await?;
                (transaction, _) =
                    query(transaction, "RELEASE SAVEPOINT candidate_claim", vec![]).await?;
                transaction =
                    fail_other_release(transaction, lease, (run_id, &published_by, server)).await?;
                after = Some(candidate);
                continue;
            }
            let refrozen = starting.snapshot_id != candidate.request_json.snapshot_id;
            let claim;
            (transaction, claim) = publish_claim(transaction, starting).await?;
            if refrozen {
                (transaction, _) = query(
                    transaction,
                    "UPDATE sqb_runs SET node_set_storage_id=last_event_storage_id WHERE run_id=$1",
                    vec![Parameter::Id(run_id)],
                )
                .await?;
            }
            (transaction, _) =
                query(transaction, "RELEASE SAVEPOINT candidate_claim", vec![]).await?;
            commit(check_lease(transaction, lease).await?).await?;
            return Ok((Some(claim), failed));
        }
    }
}

/// The release that published `snapshot_id`, with the server's, when they differ; a run pinned to it never launches.
async fn other_release(
    transaction: ControlTransaction,
    snapshot_id: Uuid,
) -> Result<(ControlTransaction, Option<(String, &'static str)>), ControlError> {
    let Some(server) = release_version() else {
        return Ok((transaction, None));
    };
    let (transaction, rows) = query(
        transaction,
        "SELECT sqb_version FROM sqb_snapshots WHERE snapshot_id=$1",
        vec![Parameter::Id(snapshot_id)],
    )
    .await?;
    let published_by: Option<String> = rows
        .first()
        .and_then(|row| row.get("sqb_version"))
        .and_then(serde_json::Value::as_str)
        .filter(|published_by| *published_by != server)
        .map(str::to_owned);
    Ok((
        transaction,
        published_by.map(|published_by| (published_by, server)),
    ))
}

/// Under the savepoint `candidate_claim`, the request `request` starts with once its claims are reserved; none, with the savepoint rolled back and released, when they can't all be reserved. The claims come first: they depend only on the run's job, parent, pools and database file, which the version a member moves to keeps, and a member waiting for them then does no version work.
async fn reserved_start(
    transaction: ControlTransaction,
    request: &RunRequest,
    (limits, file): (&BTreeMap<String, NonZeroU32>, Option<&str>),
) -> Result<(ControlTransaction, Option<RunRequest>), ControlError> {
    let (transaction, _) = query(transaction, "SAVEPOINT candidate_claim", vec![]).await?;
    let (transaction, reserved) = reserve_claims(transaction, request, limits, file).await?;
    if !reserved {
        let (transaction, _) =
            query(transaction, "ROLLBACK TO SAVEPOINT candidate_claim", vec![]).await?;
        let (transaction, _) =
            query(transaction, "RELEASE SAVEPOINT candidate_claim", vec![]).await?;
        return Ok((transaction, None));
    }
    let (transaction, starting) = member_on_newest(transaction, request)
        .await
        .map_err(|error| error.for_run(request.run_id))?;
    Ok((transaction, Some(starting)))
}
