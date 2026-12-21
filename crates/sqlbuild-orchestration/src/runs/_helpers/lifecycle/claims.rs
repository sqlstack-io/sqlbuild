//! Reserve a claimed run's pool slots all or none, then take each free node it writes and wait in claim order for the rest.

use dagnet_server::runs::main::claim_id::claim_id;
use dagnet_server::runs::main::job_group_key::job_group_key;
use dagnet_server::runs::main::reserve_nodes::reserve_nodes;
use std::collections::BTreeSet;

use serde_json::json;
use uuid::Uuid;

use crate::runs::_helpers::groups::admission::limit_waiters;
use crate::runs::_helpers::groups::selection::not_waited_for;
use crate::runs::_helpers::lifecycle::events::append_run_event;
use crate::runs::_helpers::lifecycle::unreadable::{
    decode_failure, fail_unreadable_record, logged_unreadable_records, unreadable_run_id,
};
use crate::runs::models::{LimitWaiter, QueueCandidate, RunClaim, RunDispatch, RunRequest};
use crate::snapshots::main::reads::snapshot_database_files::snapshot_database_files;
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::runs::constants::NODE_WAITS_EVENT;
use dagnet_server::runs::constants::NOT_WAITED_FOR_KEY;
use dagnet_server::runs::constants::RUN_CLAIMED_EVENT;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;

use dagnet_store::store::models::ControlStore;
use dagnet_store::store::models::TransactionMode;
use dagnet_store::store::models::{ControlTransaction, LeaseStep, NullKind, Parameter};

/// Queued candidates with their local database file and whether their parent still awaits admission, plus records that failed to decode.
pub(crate) type QueuedPage = (
    Vec<(QueueCandidate, Option<String>, bool)>,
    Option<(Uuid, String)>,
);

/// Read up to the first addressable decode failure so later corrupt records cannot delay higher-priority work.
pub(crate) async fn queued_page(
    transaction: ControlTransaction,
    after: Option<&QueueCandidate>,
    dispatch: RunDispatch<'_>,
) -> Result<(ControlTransaction, QueuedPage), ControlError> {
    let locking = if transaction.is_postgres() {
        " FOR UPDATE OF r SKIP LOCKED"
    } else {
        ""
    };
    let (transaction, rows) = query(transaction,
            &format!("SELECT r.run_id, r.request_json, r.queued_at, p.run_id AS waiting_parent \
             FROM sqb_runs r LEFT JOIN sqb_runs p ON p.run_id=r.parent_run_id AND p.kind='group' AND p.status='queued' \
             WHERE r.status='queued' AND r.kind<>'group' AND r.cancel_requested_at IS NULL \
             AND r.worker_instance IS NULL \
             AND ($4 IS NULL OR (r.location_id=$4 AND r.target=$5)) \
             AND ($1 IS NULL OR r.priority<$1 OR (r.priority=$1 AND (r.queued_at>$2 OR (r.queued_at=$2 AND r.run_id>$3)))) \
             ORDER BY r.priority DESC, r.queued_at, r.run_id LIMIT 100{locking}"),
            vec![after.map_or(Parameter::Null(NullKind::Integer), |value| Parameter::Integer(value.request_json.priority)),
                Parameter::OptionalTime(after.map(|value| value.queued_at)),
                Parameter::OptionalId(after.map(|value| value.request_json.run_id)),
                Parameter::OptionalId(dispatch.scope.map(|(location, _)| location)),
                Parameter::OptionalText(dispatch.scope.map(|(_, target)| target.to_owned()))]).await?;
    let mut page: Vec<(QueueCandidate, bool)> = Vec::with_capacity(rows.len());
    let mut unreadable = None;
    for row in rows {
        let key = row.clone();
        match decode_row::<QueueCandidate>(row) {
            Ok(candidate) => {
                let waiting = candidate
                    .request_json
                    .parent_run_id
                    .is_some_and(|parent| key["waiting_parent"] == parent.to_string());
                page.push((candidate, waiting));
            }
            Err(error) => {
                let detail = decode_failure(error);
                if let Some(run_id) = unreadable_run_id(&key, &detail) {
                    if page.is_empty() {
                        unreadable = Some((run_id, detail));
                    }
                    break;
                }
            }
        }
    }
    let snapshots: BTreeSet<_> = page
        .iter()
        .filter(|(_, waiting)| !waiting)
        .map(|(candidate, _)| candidate.request_json.snapshot_id)
        .collect();
    let (transaction, files) = snapshot_database_files(transaction, &snapshots).await?;
    let page: Vec<(QueueCandidate, Option<String>, bool)> = page
        .into_iter()
        .map(|(candidate, waiting)| {
            let file = files.get(&candidate.request_json.snapshot_id).cloned();
            (candidate, file, waiting)
        })
        .collect();
    Ok((transaction, (page, unreadable)))
}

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
