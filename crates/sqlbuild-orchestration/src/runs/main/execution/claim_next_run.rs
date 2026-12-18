//! Claim priority-ordered work without allowing a blocked page to starve later candidates.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::ops::ControlFlow;

use uuid::Uuid;

use crate::runs::_helpers::groups::admission::{admission_limits, earlier_waiter_blocks};
use crate::runs::_helpers::groups::selection::child_ready;
use crate::runs::_helpers::groups::versions::member_on_newest;
use crate::runs::_helpers::lifecycle::claims::{
    begin_scan, committed_claim, end_scan, queued_page, reserve_claims,
};
use crate::runs::_helpers::lifecycle::unreadable::{fail_other_release, fail_unreadable_run};
use crate::runs::models::{JobGroupContext, QueueCandidate, RunClaim, RunDispatch, RunRequest};
use crate::scheduler::models::SchedulerLease;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, ControlTransaction};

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
            Ok(ControlFlow::Continue(())) => continue,
            Ok(ControlFlow::Break(claim)) => return Ok(claim),
            Err(error) => return Err(error),
        }
    }
}

async fn claim_once(
    store: &ControlStore,
    lease: &SchedulerLease,
    limits: &BTreeMap<String, NonZeroU32>,
    dispatch: RunDispatch<'_>,
) -> Result<ControlFlow<Option<RunClaim>>, ControlError> {
    let (mut transaction, waiters) = begin_scan(store, lease, dispatch).await?;
    let mut after: Option<QueueCandidate> = None;
    let mut groups: BTreeMap<Uuid, JobGroupContext> = BTreeMap::new();
    loop {
        let (page, unreadable);
        (transaction, (page, unreadable)) =
            queued_page(transaction, after.as_ref(), dispatch).await?;
        if page.is_empty() {
            let retry = unreadable.is_some();
            end_scan(transaction, lease, unreadable).await?;
            return Ok(if retry {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(None)
            });
        }
        for (candidate, file, waiting_parent) in page {
            let file: Option<&str> = file.as_deref();
            if waiting_parent || !candidate.request_json.due(transaction.now) {
                after = Some(candidate);
                continue;
            }
            let run_id = candidate.request_json.run_id;
            let ready;
            (transaction, (groups, ready)) =
                child_ready(transaction, &candidate.request_json, groups)
                    .await
                    .map_err(|error| error.for_run(run_id))?;
            // An admitted group holds its snapshot's local file for one member at a time.
            // Don't open and roll back a savepoint for every sibling behind that worker.
            let request = &candidate.request_json;
            let file_busy = file.is_some()
                && request.parent_run_id.is_some_and(|parent| {
                    let group = &groups[&parent];
                    group.parent.request_json.snapshot_id == request.snapshot_id
                        && group
                            .children
                            .iter()
                            .any(|child| child.state.worker_instance.is_some())
                });
            if !ready || file_busy {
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
            let other_release;
            (transaction, other_release) =
                fail_other_release(transaction, lease, (run_id, starting.snapshot_id)).await?;
            if other_release {
                end_scan(transaction, lease, None).await?;
                return Ok(ControlFlow::Continue(()));
            }
            let claim =
                committed_claim(transaction, (&candidate.request_json, starting), lease).await?;
            return Ok(ControlFlow::Break(Some(claim)));
        }
    }
}

/// Reserve claims before version work so a waiting member does not change its snapshot.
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
