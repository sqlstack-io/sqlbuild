//! Serialized leases fence results from replaced location instances and uncertain poll retries; plans go last, a poll takes only the work its scope names and never a plan it names as held, and a plan or republish never moves to another instance. A poll with nothing due reads that without waiting for the writer.

use uuid::Uuid;

use crate::platform::_helpers::location::unread_plans::unread_plans_filter;
use crate::platform::_helpers::location::work_lease::claim_lease;
use crate::platform::_helpers::location::work_poll::poll_parameters;
use crate::platform::_helpers::location::work_stall::{
    stall_parameters, stall_window, stalled_work_sql,
};
use crate::platform::main::installation::require_instance::require_instance;
use crate::platform::main::work::fail_stalled_work::fail_stalled_work;
use crate::platform::main::work::read_location_work::read_location_work;
use crate::platform::models::{LocationWorkClaim, LocationWorkPoll};
use crate::store::errors::ControlError;
use crate::store::main::begin::begin;
use crate::store::main::commit::commit;
use crate::store::main::query::query;
use crate::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};
use crate::store::types::Row;

pub async fn claim_location_work(
    store: &ControlStore,
    location_id: Uuid,
    poll: &LocationWorkPoll,
) -> Result<Option<LocationWorkClaim>, ControlError> {
    if !writer_due(store, location_id, poll).await? {
        return Ok(None);
    }
    let transaction = require_instance(
        begin(store, TransactionMode::Write).await?,
        (location_id, poll.session_id, &poll.target),
    )
    .await?;
    let (transaction, _) =
        fail_stalled_work(transaction, Some((location_id, &poll.target))).await?;
    let now = transaction.now;
    let (transaction, rows) = claimable(transaction, location_id, poll).await?;
    let Some(row) = rows.first() else {
        commit(transaction).await?;
        return Ok(None);
    };
    let request_id = serde_json::from_value(row["request_id"].clone())
        .map_err(|error| ControlError::Invalid(format!("invalid work identity: {error}")))?;
    let (transaction, stored) = read_location_work(transaction, request_id).await?;
    let stored = stored.ok_or_else(|| ControlError::Invalid("location work disappeared".into()))?;
    let (claim_id, lease_expires_at) = claim_lease(&stored, poll.session_id, now)?;
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_location_work SET claim_id=$1, session_id=$2, claimed_until=$3, \
         last_progress_at=CASE WHEN claim_id=$1 THEN last_progress_at END, \
         progress_step=CASE WHEN claim_id=$1 THEN progress_step END WHERE request_id=$4",
        vec![
            Parameter::Id(claim_id),
            Parameter::Id(poll.session_id),
            Parameter::Time(lease_expires_at),
            Parameter::Id(request_id),
        ],
    )
    .await?;
    commit(transaction).await?;
    Ok(Some(LocationWorkClaim {
        request: stored.record.request_json,
        generation: stored.record.generation,
        claim_id,
        session_id: poll.session_id,
        lease_expires_at,
    }))
}

/// Whether a poll needs the writer, read without it: work the poll may claim, or stalled work or a plan no one waits for at its location target to end. The writer checks each again, so a poll that read nothing due returns none, and the next one takes what arrived since.
async fn writer_due(
    store: &ControlStore,
    location_id: Uuid,
    poll: &LocationWorkPoll,
) -> Result<bool, ControlError> {
    let transaction = require_instance(
        begin(store, TransactionMode::Read).await?,
        (location_id, poll.session_id, &poll.target),
    )
    .await?;
    let (transaction, claimable) = claimable(transaction, location_id, poll).await?;
    if !claimable.is_empty() {
        commit(transaction).await?;
        return Ok(true);
    }
    let (transaction, window) = stall_window(transaction).await?;
    let mut parameters: Vec<Parameter> = stall_parameters(&window);
    parameters.extend([
        Parameter::Id(location_id),
        Parameter::Text(poll.target.clone()),
    ]);
    let (transaction, stalled) = query(
        transaction,
        &format!(
            "SELECT 1 AS due FROM sqb_location_work w WHERE {} \
             AND w.location_id=$5 AND w.target=$6 LIMIT 1",
            stalled_work_sql(1, &window)
        ),
        parameters,
    )
    .await?;
    if !stalled.is_empty() {
        commit(transaction).await?;
        return Ok(true);
    }
    let (filter, parameters) =
        unread_plans_filter(transaction.now, Some((location_id, &poll.target)));
    let (transaction, unread) = query(
        transaction,
        &format!("SELECT 1 AS due FROM sqb_location_work w WHERE {filter} LIMIT 1"),
        parameters,
    )
    .await?;
    commit(transaction).await?;
    Ok(!unread.is_empty())
}

/// The next work `poll` may claim at `transaction`'s time, as one row with its request ID, or none: plans go last, it takes only the work its scope names and never a plan it holds, and a plan or republish stays with the instance that claimed it.
async fn claimable(
    transaction: ControlTransaction,
    location_id: Uuid,
    poll: &LocationWorkPoll,
) -> Result<(ControlTransaction, Vec<Row>), ControlError> {
    let (held, parameters) = poll_parameters(location_id, poll, transaction.now)?;
    query(transaction,
        &format!("SELECT w.request_id FROM sqb_location_work w WHERE w.location_id=$1 AND w.target=$2 \
         AND w.expires_at>$3 AND w.completed_at IS NULL{held} \
         AND (w.claimed_until IS NULL OR w.claimed_until<=$3 OR w.session_id=$4) \
         AND (w.claim_id IS NULL OR w.session_id=$4 OR w.request_json->'work'->>'kind' NOT IN ('plan','republish')) \
         AND (($5 IN ('all','work') AND w.request_json->'work'->>'kind' IN ('check_connection','sync_warehouse')) \
         OR ($5 IN ('all','plans') AND w.request_json->'work'->>'kind'='plan') \
         OR ($5<>'plans' AND w.request_json->'work'->>'kind'='republish') OR ($5 IN ('all','work') AND EXISTS ( \
         SELECT 1 FROM sqb_sensor_evaluation_events e JOIN sqb_triggers t ON t.trigger_id=e.trigger_id \
         JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id JOIN sqb_scheduler_lease l ON l.name='scheduler' \
         WHERE e.evaluation_id=w.request_id AND e.phase='requested' AND s.status='running' \
         AND t.snapshot_id=w.snapshot_id AND t.removed_in_snapshot_id IS NULL AND l.expires_at>$3 \
         AND l.epoch=CAST(e.fact_json->'request'->>'epoch' AS BIGINT) \
         AND NOT EXISTS (SELECT 1 FROM sqb_sensor_evaluation_events f \
         WHERE f.evaluation_id=e.evaluation_id AND f.phase<>'requested')))) \
         ORDER BY CASE WHEN w.request_json->'work'->>'kind'='plan' THEN 1 ELSE 0 END, w.requested_at, w.request_id LIMIT 1"),
        parameters).await
}
