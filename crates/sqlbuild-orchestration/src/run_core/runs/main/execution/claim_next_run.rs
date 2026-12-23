//! Claim priority-ordered work without allowing a blocked page to starve later candidates.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::ops::ControlFlow;

use uuid::Uuid;

use crate::run_core::runs::_helpers::groups::selection::child_ready;
use crate::run_core::runs::_helpers::groups::versions::member_on_newest;
use crate::run_core::runs::_helpers::lifecycle::claims::{begin_scan, committed_claim, end_scan};
use crate::run_core::runs::_helpers::lifecycle::unreadable::{
    fail_other_release, fail_unreadable_run,
};
use crate::run_core::runs::models::JobGroupContext;
use crate::run_core::runs::models::RunDispatch;
use crate::run_core::runs::types::{RunHost, RunRequestFields};
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::main::claims::reserve_claims::reserve_claims;
use dagnet_server::runs::main::queue::admission_limits::admission_limits;
use dagnet_server::runs::main::queue::earlier_waiter_blocks::earlier_waiter_blocks;
use dagnet_server::runs::models::{LimitWaiter, QueueCandidate};
use dagnet_server::runs::types::AdmissionRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction};

/// Limits come from one installation configuration, never from competing per-job declarations. A run whose snapshot another SQLBuild release published fails before launch. A queued run whose own stored record doesn't decode fails with its decode error in the claim's transaction, and the claim moves on past it. A group member whose readiness needs its group's snapshot, and that snapshot can't be read, fails on its own and the claim moves on; a plain run reads no snapshot here. A run frozen again from a newer version gets a new node set, which a run page holding an older version reads whole.
pub async fn claim_next_run<'a, H: RunHost>(
    store: &ControlStore,
    lease: &SchedulerLease,
    limits: &BTreeMap<String, NonZeroU32>,
    dispatch: impl Into<RunDispatch<'a>>,
) -> Result<Option<H::Claim>, ControlError> {
    let dispatch: RunDispatch<'a> = dispatch.into();
    loop {
        match claim_once::<H>(store, lease, limits, dispatch).await {
            Err(ControlError::UnreadableSnapshot {
                run_id: Some(run_id),
                ..
            }) => fail_unreadable_run::<H>(store, lease, run_id).await?,
            Ok(ControlFlow::Continue(())) => continue,
            Ok(ControlFlow::Break(claim)) => return Ok(claim),
            Err(error) => return Err(error),
        }
    }
}

async fn claim_once<H: RunHost>(
    store: &ControlStore,
    lease: &SchedulerLease,
    limits: &BTreeMap<String, NonZeroU32>,
    dispatch: RunDispatch<'_>,
) -> Result<ControlFlow<Option<H::Claim>>, ControlError> {
    let (mut transaction, waiters) = begin_scan::<H>(store, lease, dispatch).await?;
    let mut after: Option<QueueCandidate<H::Request>> = None;
    let mut groups: BTreeMap<Uuid, JobGroupContext<H>> = BTreeMap::new();
    loop {
        let (page, unreadable);
        (transaction, (page, unreadable)) = queued_page(
            transaction,
            after.as_ref(),
            dispatch.scope,
            H::database_files,
        )
        .await?;
        if page.is_empty() {
            let retry = unreadable.is_some();
            end_scan::<H>(transaction, lease, unreadable).await?;
            return Ok(if retry {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(None)
            });
        }
        for (candidate, file, waiting_parent) in page {
            let file: Option<&str> = file.as_deref();
            if waiting_parent {
                after = Some(candidate);
                continue;
            }
            let starting;
            (transaction, groups, starting) =
                startable::<H>(transaction, &candidate, groups, (&waiters, limits, file)).await?;
            let Some(starting) = starting else {
                after = Some(candidate);
                continue;
            };
            let run_id = candidate.request_json.run_id();
            let other_release;
            (transaction, other_release) =
                fail_other_release::<H>(transaction, lease, (run_id, starting.snapshot_id()))
                    .await?;
            if other_release {
                end_scan::<H>(transaction, lease, None).await?;
                return Ok(ControlFlow::Continue(()));
            }
            let claim =
                committed_claim::<H>(transaction, (&candidate.request_json, starting), lease)
                    .await?;
            return Ok(ControlFlow::Break(Some(claim)));
        }
    }
}

/// The request queued `candidate` starts from when it can start now: it is due, its group lets it start, no earlier waiter needs its limits, and its claims are reserved; none otherwise.
async fn startable<H: RunHost>(
    transaction: ControlTransaction,
    candidate: &QueueCandidate<H::Request>,
    groups: BTreeMap<Uuid, JobGroupContext<H>>,
    (waiters, limits, file): (&[LimitWaiter], &BTreeMap<String, NonZeroU32>, Option<&str>),
) -> Result<
    (
        ControlTransaction,
        BTreeMap<Uuid, JobGroupContext<H>>,
        Option<H::Request>,
    ),
    ControlError,
> {
    let request = &candidate.request_json;
    if !request.ready_at(transaction.now) {
        return Ok((transaction, groups, None));
    }
    let (transaction, (groups, ready)) = child_ready::<H>(transaction, request, groups, file)
        .await
        .map_err(|error| error.for_run(request.run_id()))?;
    if !ready || earlier_waiter_blocks(waiters, candidate, &admission_limits(request, [], file)) {
        return Ok((transaction, groups, None));
    }
    let (transaction, starting) = reserved_start::<H>(transaction, request, (limits, file)).await?;
    Ok((transaction, groups, starting))
}

/// Reserve claims before version work so a waiting member does not change its snapshot.
async fn reserved_start<H: RunHost>(
    transaction: ControlTransaction,
    request: &H::Request,
    (limits, file): (&BTreeMap<String, NonZeroU32>, Option<&str>),
) -> Result<(ControlTransaction, Option<H::Request>), ControlError> {
    let (transaction, _) = query(transaction, "SAVEPOINT candidate_claim", vec![]).await?;
    let (transaction, reserved) = reserve_claims(transaction, request, limits, file).await?;
    if !reserved {
        let (transaction, _) =
            query(transaction, "ROLLBACK TO SAVEPOINT candidate_claim", vec![]).await?;
        let (transaction, _) =
            query(transaction, "RELEASE SAVEPOINT candidate_claim", vec![]).await?;
        return Ok((transaction, None));
    }
    let (transaction, starting) = member_on_newest::<H>(transaction, request)
        .await
        .map_err(|error| error.for_run(request.run_id()))?;
    Ok((transaction, Some(starting)))
}

use dagnet_server::runs::main::queue::queued_page::queued_page;
