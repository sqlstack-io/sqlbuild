//! Reserve a claimed run's pool slots all or none, then take each free node it writes and wait in claim order for the rest.

use dagnet_server::runs::main::claims::claim_id::claim_id;
use dagnet_server::runs::main::claims::job_group_key::job_group_key;
use dagnet_server::runs::main::claims::reserve_nodes::reserve_nodes;

use serde_json::json;
use uuid::Uuid;

use crate::runs::_helpers::groups::admission::limit_waiters;
use crate::runs::_helpers::groups::selection::not_waited_for;
use crate::runs::_helpers::lifecycle::events::append_run_event;
use crate::runs::_helpers::lifecycle::unreadable::{
    fail_unreadable_record, logged_unreadable_records,
};
use crate::runs::models::{RunClaim, RunDispatch, RunRequest};
use dagnet_server::runs::models::LimitWaiter;

use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::constants::NODE_WAITS_EVENT;
use dagnet_server::runs::constants::NOT_WAITED_FOR_KEY;
use dagnet_server::runs::constants::RUN_CLAIMED_EVENT;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;

use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::models::{ControlTransaction, LeaseStep, Parameter};

/// Claim `starting`, the start of queued `request`, and commit: a member moved to a newer version gets that version's node set, which a run page holding an older version reads whole.
pub(crate) async fn committed_claim(
    transaction: ControlTransaction,
    (request, starting): (&RunRequest, RunRequest),
    lease: &SchedulerLease,
) -> Result<RunClaim, ControlError> {
    let refrozen = starting.snapshot_id != request.snapshot_id;
    let (mut transaction, claim) = publish_claim(transaction, starting).await?;
    if refrozen {
        (transaction, _) = query(
            transaction,
            "UPDATE sqb_runs SET node_set_storage_id=last_event_storage_id WHERE run_id=$1",
            vec![Parameter::Id(request.run_id)],
        )
        .await?;
    }
    let (transaction, _) = query(transaction, "RELEASE SAVEPOINT candidate_claim", vec![]).await?;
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
    Ok(claim)
}

/// Publish ownership once its slots are reserved, then take its nodes in the order runs are claimed.
pub(crate) async fn publish_claim(
    transaction: ControlTransaction,
    request: RunRequest,
) -> Result<(ControlTransaction, RunClaim), ControlError> {
    let (transaction, job_group_key) = job_group_key(transaction, request.parent_run_id).await?;
    let claim = RunClaim {
        claim_id: claim_id(request.run_id),
        request,
        job_group_key,
    };
    let now = transaction.now;
    let (transaction, claimed) = query(
        transaction,
        "UPDATE sqb_runs SET worker_instance=$2, claimed_at=$3, last_heartbeat_at=$3 \
         WHERE run_id=$1 AND worker_instance IS NULL RETURNING run_id",
        vec![
            Parameter::Id(claim.request.run_id),
            Parameter::Id(claim.claim_id),
            Parameter::Time(now),
        ],
    )
    .await?;
    if claimed.is_empty() {
        return Err(ControlError::Invalid("run is already claimed".into()));
    }
    let (transaction, excluded) = not_waited_for(transaction, &claim.request).await?;
    let mut payload = json!({"claim": claim});
    if !excluded.is_empty() {
        payload[NOT_WAITED_FOR_KEY] = json!(excluded);
    }
    let (transaction, claimed) = append_run_event(
        transaction,
        (claim.request.run_id, claim.claim_id),
        RUN_CLAIMED_EVENT,
        payload,
    )
    .await?;
    let (transaction, waits) = reserve_nodes(transaction, &claim.request, claimed).await?;
    let (transaction, cursor) = if waits.is_empty() {
        (transaction, claimed)
    } else {
        append_run_event(
            transaction,
            (
                claim.request.run_id,
                Uuid::new_v5(&claim.claim_id, NODE_WAITS_EVENT.as_bytes()),
            ),
            NODE_WAITS_EVENT,
            json!({"waits": waits}),
        )
        .await?
    };
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_runs SET last_event_storage_id=$1 WHERE run_id=$2",
        vec![
            Parameter::Integer(cursor),
            Parameter::Id(claim.request.run_id),
        ],
    )
    .await?;
    Ok((transaction, claim))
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
    limit_waiters(transaction, dispatch.eligible).await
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
