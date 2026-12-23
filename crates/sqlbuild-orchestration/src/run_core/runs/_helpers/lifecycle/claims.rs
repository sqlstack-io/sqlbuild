//! Reserve a claimed run's pool slots all or none, then take each free node it writes and wait in claim order for the rest.

use uuid::Uuid;

use crate::run_core::runs::_helpers::groups::admission::limit_waiters;
use crate::run_core::runs::_helpers::groups::selection::not_waited_for;
use crate::run_core::runs::_helpers::lifecycle::events::append_run_event;
use crate::run_core::runs::_helpers::lifecycle::unreadable::{
    fail_unreadable_record, logged_unreadable_records,
};
use crate::run_core::runs::models::RunDispatch;
use crate::run_core::runs::types::{RunHost, RunRequestFields};
use dagnet_server::runs::models::LimitWaiter;
use dagnet_server::runs::types::AdmissionRequest;

use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::models::SchedulerLease;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;

use crate::run_core::runs::_helpers::groups::selection::child_ready;
use crate::run_core::runs::_helpers::groups::versions::member_on_newest;
use crate::run_core::runs::models::JobGroupContext;
use dagnet_server::runs::main::claims::reserve_claims::reserve_claims;
use dagnet_server::runs::main::queue::admission_limits::admission_limits;
use dagnet_server::runs::main::queue::earlier_waiter_blocks::earlier_waiter_blocks;
use dagnet_server::runs::models::QueueCandidate;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::models::{ControlTransaction, LeaseStep};
use std::collections::BTreeMap;
use std::num::NonZeroU32;

/// Claim `starting`, the start of queued `request`, and commit: a member moved to a newer version gets that version's node set, which a run page holding an older version reads whole.
pub(crate) async fn committed_claim<H: RunHost>(
    transaction: ControlTransaction,
    (request, starting): (&H::Request, H::Request),
    lease: &SchedulerLease,
) -> Result<H::Claim, ControlError> {
    let refrozen = starting.snapshot_id() != request.snapshot_id();
    let (transaction, claim) = publish_claim::<H>(transaction, starting).await?;
    dagnet_server::runs::main::claims::commit_claim::commit_claim(
        transaction,
        lease,
        request.run_id(),
        refrozen,
    )
    .await?;
    Ok(claim)
}

/// Publish ownership once its slots are reserved, then take its nodes in the order runs are claimed.
pub(crate) async fn publish_claim<H: RunHost>(
    transaction: ControlTransaction,
    request: H::Request,
) -> Result<(ControlTransaction, H::Claim), ControlError> {
    dagnet_server::runs::main::claims::publish_claim::publish_claim(
        transaction,
        request,
        not_waited_for::<H>,
        append_run_event::<H>,
    )
    .await
}
/// Rebuild the waiter order under the current lease after every committed failure.
pub(crate) async fn begin_scan<H: RunHost>(
    store: &ControlStore,
    lease: &SchedulerLease,
    dispatch: RunDispatch<'_>,
) -> Result<(ControlTransaction, Vec<LimitWaiter>), ControlError> {
    let transaction = check_lease(
        begin(store, TransactionMode::Write).await?,
        lease,
        LeaseStep {
            name: "claiming the next run",
            run_id: None,
        },
    )
    .await?;
    limit_waiters::<H>(transaction, dispatch.eligible).await
}

/// Commit a scan without a claim, recording a bad row before releasing the writer and logging it only after commit.
pub(crate) async fn end_scan<H: RunHost>(
    mut transaction: ControlTransaction,
    lease: &SchedulerLease,
    diagnostic: Option<(Uuid, String)>,
) -> Result<(), ControlError> {
    if let Some((run_id, detail)) = &diagnostic {
        transaction = fail_unreadable_record::<H>(transaction, lease, (*run_id, detail)).await?;
    }
    commit(
        check_lease(
            transaction,
            lease,
            LeaseStep {
                name: "claiming the next run",
                run_id: None,
            },
        )
        .await?,
    )
    .await?;
    logged_unreadable_records(diagnostic);
    Ok(())
}

/// The request queued `candidate` starts from when it can start now: it is due, its group lets it start, no earlier waiter needs its limits, and its claims are reserved; none otherwise.
pub(crate) async fn startable<H: RunHost>(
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
