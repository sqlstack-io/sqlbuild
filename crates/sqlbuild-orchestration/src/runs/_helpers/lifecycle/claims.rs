//! Reserve a claimed run's pool slots all or none, then take each free node it writes and wait in claim order for the rest.

use uuid::Uuid;

use crate::run_core::runs::_helpers::groups::admission::limit_waiters;
use crate::run_core::runs::_helpers::groups::selection::not_waited_for;
use crate::run_core::runs::_helpers::lifecycle::events::append_run_event;
use crate::run_core::runs::models::RunDispatch;
use crate::runs::_helpers::lifecycle::unreadable::{
    fail_unreadable_record, logged_unreadable_records,
};
use crate::runs::models::{RunClaim, RunRequest};
use dagnet_server::runs::models::LimitWaiter;

use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::models::SchedulerLease;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;

use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::models::{ControlTransaction, LeaseStep};

/// Claim `starting`, the start of queued `request`, and commit: a member moved to a newer version gets that version's node set, which a run page holding an older version reads whole.
pub(crate) async fn committed_claim(
    transaction: ControlTransaction,
    (request, starting): (&RunRequest, RunRequest),
    lease: &SchedulerLease,
) -> Result<RunClaim, ControlError> {
    let refrozen = starting.snapshot_id != request.snapshot_id;
    let (transaction, claim) = publish_claim(transaction, starting).await?;
    dagnet_server::runs::main::claims::commit_claim::commit_claim(
        transaction,
        lease,
        request.run_id,
        refrozen,
    )
    .await?;
    Ok(claim)
}

/// Publish ownership once its slots are reserved, then take its nodes in the order runs are claimed.
pub(crate) async fn publish_claim(
    transaction: ControlTransaction,
    request: RunRequest,
) -> Result<(ControlTransaction, RunClaim), ControlError> {
    dagnet_server::runs::main::claims::publish_claim::publish_claim(
        transaction,
        request,
        not_waited_for::<crate::runs::models::SqlRunHost>,
        append_run_event::<crate::runs::models::SqlRunHost>,
    )
    .await
}
/// Rebuild the waiter order under the current lease after every committed failure.
pub(crate) async fn begin_scan(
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
    limit_waiters::<crate::runs::models::SqlRunHost>(transaction, dispatch.eligible).await
}

/// Commit a scan without a claim, recording a bad row before releasing the writer and logging it only after commit.
pub(crate) async fn end_scan(
    mut transaction: ControlTransaction,
    lease: &SchedulerLease,
    diagnostic: Option<(Uuid, String)>,
) -> Result<(), ControlError> {
    if let Some((run_id, detail)) = &diagnostic {
        transaction = fail_unreadable_record(transaction, lease, (*run_id, detail)).await?;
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
