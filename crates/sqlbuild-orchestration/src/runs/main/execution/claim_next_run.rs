//! Claim priority-ordered work without allowing a blocked page to starve later candidates.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use sqlbuild_recall::schema::models::ColumnType;

use crate::runs::_helpers::groups::admission::{
    admission_limits, earlier_waiter_blocks, limit_waiters,
};
use crate::runs::_helpers::groups::selection::child_ready;
use crate::runs::_helpers::groups::versions::member_on_newest;
use crate::runs::_helpers::lifecycle::claims::{publish_claim, reserve_claims};
use crate::runs::_helpers::lifecycle::unreadable::fail_unreadable_run;
use crate::runs::models::{QueueCandidate, RunClaim, RunDispatch, RunRequest};
use crate::scheduler::main::check_lease::check_lease;
use crate::scheduler::models::SchedulerLease;
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::decode_row::decode_row;
use crate::store::main::query::query;
use crate::store::models::{
    Connection, ControlStore, ControlTransaction, Parameter, TransactionMode,
};

/// Limits come from one installation configuration, never from competing per-job declarations. A group member whose readiness needs its group's snapshot, and that snapshot can't be read, fails on its own and the claim moves on; a plain run reads no snapshot here.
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
            claimed => return claimed,
        }
    }
}

async fn claim_once(
    store: &ControlStore,
    lease: &SchedulerLease,
    limits: &BTreeMap<String, NonZeroU32>,
    dispatch: RunDispatch<'_>,
) -> Result<Option<RunClaim>, ControlError> {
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
    loop {
        let rows;
        (transaction, rows) = query(transaction,
            &format!("SELECT r.request_json, r.queued_at FROM sqb_runs r WHERE r.status='queued' AND r.kind<>'group' AND r.cancel_requested_at IS NULL \
             AND r.worker_instance IS NULL \
             AND ($4 IS NULL OR (r.location_id=$4 AND r.target=$5)) \
             AND ($1 IS NULL OR r.priority<$1 OR (r.priority=$1 AND (r.queued_at>$2 OR (r.queued_at=$2 AND r.run_id>$3)))) \
             ORDER BY r.priority DESC, r.queued_at, r.run_id LIMIT 100{locking}"),
            vec![after.as_ref().map_or(Parameter::Null(ColumnType::Integer), |value| Parameter::Integer(value.request_json.priority)),
                Parameter::OptionalTime(after.as_ref().map(|value| value.queued_at)),
                Parameter::OptionalId(after.as_ref().map(|value| value.request_json.run_id)),
                Parameter::OptionalId(dispatch.scope.map(|(location, _)| location)),
                Parameter::OptionalText(dispatch.scope.map(|(_, target)| target.to_owned()))]).await?;
        if rows.is_empty() {
            commit(check_lease(transaction, lease).await?).await?;
            return Ok(None);
        }
        for row in rows {
            let candidate: QueueCandidate = decode_row(row)?;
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
            let wanted = admission_limits(&candidate.request_json, []);
            if earlier_waiter_blocks(&waiters, &candidate, &wanted) {
                after = Some(candidate);
                continue;
            }
            let starting;
            (transaction, starting) =
                reserved_start(transaction, &candidate.request_json, limits).await?;
            let Some(starting) = starting else {
                after = Some(candidate);
                continue;
            };
            let refrozen = starting.snapshot_id != candidate.request_json.snapshot_id;
            let claim;
            (transaction, claim) = publish_claim(transaction, starting).await?;
            if refrozen {
                // Its node rows were frozen again from a newer version: a run page holding an older version reads them whole.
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
            return Ok(Some(claim));
        }
    }
}

/// Under the savepoint `candidate_claim`, the request `request` starts with once its claims are reserved; none, with the savepoint rolled back and released, when they can't all be reserved. The claims come first: they depend only on the run's job, parent and pools, which the version a member moves to keeps, and a member waiting for them then does no version work.
async fn reserved_start(
    transaction: ControlTransaction,
    request: &RunRequest,
    limits: &BTreeMap<String, NonZeroU32>,
) -> Result<(ControlTransaction, Option<RunRequest>), ControlError> {
    let (transaction, _) = query(transaction, "SAVEPOINT candidate_claim", vec![]).await?;
    let (transaction, reserved) = reserve_claims(transaction, request, limits).await?;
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
